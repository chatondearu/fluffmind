//! The sync engine against the `folder` test backend, through the routes (ADR-031 § 2–3,
//! PRD-050, card sync-1): both modes, conflicts, the delete guard, the first-run dry run, a
//! partial listing, a location change, moves, the 25 MiB cap, credentials and their origin.

use std::path::{Path, PathBuf};
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use fluffmind_server::config::load_entries;
use fluffmind_server::server::{router, Config};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

struct Env {
    _root: tempfile::TempDir,
    base: PathBuf,
    app: Router,
}

const TARGETS: &str = "/api/vaults/notes/sync/targets";

impl Env {
    /// Vault `notes` (content roots `extra`, when given) with the `folder` module on.
    fn new(content_roots: &str) -> Self {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().canonicalize().unwrap();
        for dir in ["data", "notes", "remote", "other"] {
            std::fs::create_dir_all(base.join(dir)).unwrap();
        }
        std::fs::write(
            base.join("data/fluffmind.toml"),
            format!("[modules]\nenabled = [\"folder\"]\n\n[[vaults]]\nid = \"notes\"\npath = \"../notes\"\nmodules = [\"folder\"]\n{content_roots}"),
        )
        .unwrap();
        let app = router(Config {
            vaults: load_entries(&base.join("data")).unwrap(),
            data_dir: Some(base.join("data")),
            editable_vaults: true,
            test_module: true,
            sync_manual_gap: Some(Duration::ZERO),
            ..Default::default()
        })
        .unwrap();
        Self {
            _root: root,
            base,
            app,
        }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.base.join(rel)
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.path(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, rel: &str) -> Option<String> {
        std::fs::read_to_string(self.path(rel)).ok()
    }

    async fn call(&self, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
        let mut builder = Request::builder().method(method).uri(uri);
        if body.is_some() {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
        }
        let body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
        let response = self
            .app
            .clone()
            .oneshot(builder.body(body).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    /// Adds target `id` on `folder` (under the test root).
    async fn target(&self, id: &str, mode: &str, folder: &str) -> Value {
        let folder = self.path(folder).display().to_string();
        let body =
            json!({ "id": id, "kind": "folder", "mode": mode, "settings": { "folder": folder } });
        let (status, target) = self.call(Method::POST, TARGETS, Some(body)).await;
        assert_eq!(status, StatusCode::CREATED, "{target}");
        target
    }

    async fn run(&self, id: &str) -> Value {
        let uri = format!("{TARGETS}/{id}/run");
        let (status, outcome) = self.call(Method::POST, &uri, Some(json!({}))).await;
        assert_eq!(status, StatusCode::OK, "{outcome}");
        outcome
    }

    /// The `planId` the target's status shows (what the owner confirms).
    async fn shown_plan(&self, id: &str) -> String {
        let (_, list) = self.call(Method::GET, TARGETS, None).await;
        let target = list["targets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == id)
            .unwrap()
            .clone();
        target["status"]["summary"]["planId"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    }

    async fn confirm_plan(&self, id: &str, plan: &str) -> (StatusCode, Value) {
        let uri = format!("{TARGETS}/{id}/confirm");
        self.call(Method::POST, &uri, Some(json!({ "plan": plan })))
            .await
    }

    /// Confirms the plan the status shows.
    async fn confirm(&self, id: &str) -> Value {
        let plan = self.shown_plan(id).await;
        let (status, outcome) = self.confirm_plan(id, &plan).await;
        assert_eq!(status, StatusCode::OK, "{outcome}");
        outcome
    }
}

fn files(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).unwrap() {
            let path = entry.unwrap().path();
            let rel = path
                .strip_prefix(dir)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            if rel.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else {
                out.push(rel);
            }
        }
    }
    out.sort();
    out
}

#[tokio::test]
async fn backup_pushes_and_mirrors_deletes_but_never_writes_locally() {
    let env = Env::new("");
    env.write("notes/a.md", "# A\n");
    env.write("notes/b.md", "# B\n");
    env.target("nas", "backup", "remote").await;
    assert_eq!(env.run("nas").await["status"], "ok");
    assert_eq!(files(&env.path("remote")), ["a.md", "b.md"]);

    // A remote-only file, a remote edit, a remote delete: nothing changes here.
    env.write("remote/new.md", "new\n");
    env.write("remote/a.md", "# A edited there\n");
    let before = files(&env.path("notes"));
    let outcome = env.run("nas").await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    assert_eq!(files(&env.path("notes")), before);
    assert_eq!(env.read("notes/a.md").unwrap(), "# A\n");

    // A local edit and a local delete reach the remote (Q1a), the delete under the guard.
    env.write("notes/c.md", "# C\n");
    env.write("notes/d.md", "# D\n");
    env.run("nas").await;
    std::fs::remove_file(env.path("notes/b.md")).unwrap();
    let outcome = env.run("nas").await;
    assert_eq!(outcome["summary"]["deletedRemote"], 1, "{outcome}");
    assert!(env.read("remote/b.md").is_none());
}

#[tokio::test]
async fn two_way_pulls_pushes_and_an_edit_beats_a_delete() {
    let env = Env::new("");
    env.target("nas", "sync", "remote").await;
    env.write("remote/there.md", "there\n");
    env.write("notes/here.md", "here\n");
    // An empty side is no first-run question.
    env.write("notes/x.md", "x\n");
    std::fs::remove_file(env.path("remote/there.md")).unwrap();
    assert_eq!(env.run("nas").await["status"], "ok");
    env.write("remote/there.md", "there\n");
    let outcome = env.run("nas").await;
    assert_eq!(outcome["summary"]["pulled"], 1, "{outcome}");
    assert_eq!(env.read("notes/there.md").unwrap(), "there\n");
    assert_eq!(env.read("remote/here.md").unwrap(), "here\n");

    // Edited here, deleted there: the edit goes back.
    env.write("notes/here.md", "here, edited\n");
    std::fs::remove_file(env.path("remote/here.md")).unwrap();
    env.run("nas").await;
    assert_eq!(env.read("remote/here.md").unwrap(), "here, edited\n");
    // Edited there, deleted here: it comes back.
    env.write("remote/x.md", "x, edited\n");
    std::fs::remove_file(env.path("notes/x.md")).unwrap();
    env.run("nas").await;
    assert_eq!(env.read("notes/x.md").unwrap(), "x, edited\n");
    // Deleted there, untouched here: deleted here.
    std::fs::remove_file(env.path("remote/there.md")).unwrap();
    let outcome = env.run("nas").await;
    assert_eq!(outcome["summary"]["deletedLocal"], 1, "{outcome}");
    assert!(env.read("notes/there.md").is_none());
}

#[tokio::test]
async fn a_conflict_keeps_both_versions_on_both_sides() {
    let env = Env::new("");
    env.target("nas", "sync", "remote").await;
    env.write("notes/n.md", "base\n");
    env.run("nas").await;
    env.write("notes/n.md", "mine\n");
    env.write("remote/n.md", "theirs\n");
    let outcome = env.run("nas").await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    assert_eq!(outcome["summary"]["conflicts"], 1);
    assert_eq!(env.read("notes/n.md").unwrap(), "mine\n");
    assert_eq!(env.read("remote/n.md").unwrap(), "mine\n");
    let (_, list) = env
        .call(Method::GET, &format!("{TARGETS}/nas/conflicts"), None)
        .await;
    let copy = list["conflicts"][0]["copy"].as_str().unwrap().to_string();
    assert!(
        copy.starts_with("n.conflict-nas-") && copy.ends_with(".md"),
        "{copy}"
    );
    assert_eq!(env.read(&format!("notes/{copy}")).unwrap(), "theirs\n");
    assert_eq!(env.read(&format!("remote/{copy}")).unwrap(), "theirs\n");
    // Nothing left to do on the next run.
    let outcome = env.run("nas").await;
    assert_eq!(outcome["summary"]["pushed"], 0, "{outcome}");
    // The user merged and removed the copy: it leaves the list (and the remote, as a delete).
    std::fs::remove_file(env.path(&format!("notes/{copy}"))).unwrap();
    let (_, list) = env
        .call(Method::GET, &format!("{TARGETS}/nas/conflicts"), None)
        .await;
    assert_eq!(list["conflicts"], json!([]));
}

#[tokio::test]
async fn the_sync_path_ignores_content_roots_but_refuses_unsafe_remote_paths() {
    let env = Env::new("content_roots = [\"docs\"]\n");
    env.target("nas", "sync", "remote").await;
    env.write("notes/board/plan.canvas", "{}");
    env.run("nas").await;
    assert_eq!(env.read("remote/board/plan.canvas").unwrap(), "{}");
    env.write("remote/outside/x.excalidraw", "x");
    env.write("remote/.hidden/h.md", "h");
    env.write("remote/.extra-list", "../escape.md\n/abs.md\na/./b.md\n");
    let outcome = env.run("nas").await;
    assert_eq!(env.read("notes/outside/x.excalidraw").unwrap(), "x");
    assert!(env.read("notes/.hidden/h.md").is_none());
    assert!(env.read("escape.md").is_none());
    // Refused paths are listed: the run is an error (retried with backoff), nothing else lost.
    assert_eq!(outcome["status"], "error", "{outcome}");
    assert_eq!(outcome["summary"]["errors"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn a_symlinked_remote_folder_here_is_never_written_through() {
    let env = Env::new("");
    env.target("nas", "sync", "remote").await;
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(env.path("other"), env.path("notes/linked")).unwrap();
        env.write("remote/linked/a.md", "a");
        let outcome = env.run("nas").await;
        assert_eq!(outcome["status"], "error", "{outcome}");
        assert!(env.read("other/a.md").is_none());
    }
}

#[tokio::test]
async fn a_first_run_into_a_non_empty_vault_answers_a_dry_run() {
    let env = Env::new("");
    env.write("notes/a.md", "a");
    env.write("remote/b.md", "b");
    env.target("nas", "sync", "remote").await;
    let outcome = env.run("nas").await;
    assert_eq!(outcome["status"], "dry-run", "{outcome}");
    assert_eq!(
        outcome["summary"]["plan"],
        json!({ "upload": 1, "download": 1, "conflicts": 0, "deleteRemote": 0, "deleteLocal": 0, "renames": 0 })
    );
    assert!(env.read("notes/b.md").is_none() && env.read("remote/a.md").is_none());
    // The status says so until confirmed.
    let (_, list) = env.call(Method::GET, TARGETS, None).await;
    assert_eq!(list["targets"][0]["status"]["status"], "dry-run");
    assert_eq!(env.confirm("nas").await["status"], "ok");
    assert_eq!(files(&env.path("notes")), ["a.md", "b.md"]);
    assert_eq!(files(&env.path("remote")), ["a.md", "b.md"]);
}

#[tokio::test]
async fn the_mass_delete_guard_pauses_until_confirmed() {
    let env = Env::new("");
    for n in 0..4 {
        env.write(&format!("notes/{n}.md"), "x");
    }
    env.target("nas", "backup", "remote").await;
    env.run("nas").await;
    for n in 0..3 {
        std::fs::remove_file(env.path(&format!("notes/{n}.md"))).unwrap();
    }
    let outcome = env.run("nas").await;
    assert_eq!(outcome["status"], "paused", "{outcome}");
    assert_eq!(outcome["summary"]["plan"]["deleteRemote"], 3);
    assert_eq!(files(&env.path("remote")).len(), 4);
    assert_eq!(env.confirm("nas").await["status"], "ok");
    assert_eq!(files(&env.path("remote")), ["3.md"]);
}

#[tokio::test]
async fn a_partial_listing_aborts_with_no_delete() {
    let env = Env::new("");
    env.write("notes/a.md", "a");
    env.write("notes/sub/b.md", "b");
    env.target("nas", "sync", "remote").await;
    env.run("nas").await;
    env.write("remote/.fail-list", "");
    let outcome = env.run("nas").await;
    assert_eq!(outcome["status"], "error", "{outcome}");
    assert!(outcome["error"].as_str().unwrap().contains("listing"));
    assert_eq!(files(&env.path("notes")), ["a.md", "sub/b.md"]);
    assert_eq!(files(&env.path("remote")), ["a.md", "sub/b.md"]);
}

#[tokio::test]
async fn a_location_change_drops_the_state_and_asks_again() {
    let env = Env::new("");
    env.write("notes/a.md", "a");
    env.target("nas", "sync", "remote").await;
    env.run("nas").await;
    env.write("other/z.md", "z");
    let folder = env.path("other").display().to_string();
    let (status, _) = env
        .call(
            Method::PATCH,
            &format!("{TARGETS}/nas"),
            Some(json!({ "settings": { "folder": folder } })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    // `a.md` missing there is no delete: a first run, so a dry run.
    let outcome = env.run("nas").await;
    assert_eq!(outcome["status"], "dry-run", "{outcome}");
    assert_eq!(outcome["summary"]["plan"]["deleteLocal"], 0);
    assert_eq!(files(&env.path("notes")), ["a.md"]);
    env.confirm("nas").await;
    assert_eq!(files(&env.path("notes")), ["a.md", "z.md"]);
    assert_eq!(files(&env.path("other")), ["a.md", "z.md"]);
}

#[tokio::test]
async fn a_local_move_renames_on_the_remote_or_falls_back() {
    let env = Env::new("");
    let big = "x".repeat(2048);
    env.write("notes/old/a.md", &big);
    env.write("notes/old/b.md", &format!("{big}b"));
    env.target("nas", "sync", "remote").await;
    env.run("nas").await;
    std::fs::rename(env.path("notes/old/a.md"), env.path("notes/new-a.md")).unwrap();
    let outcome = env.run("nas").await;
    assert_eq!(outcome["summary"]["renamed"], 1, "{outcome}");
    assert_eq!(env.read("remote/new-a.md").unwrap(), big);
    assert!(env.read("remote/old/a.md").is_none());
    // A backend without rename: an upload and a delete.
    env.write("remote/.no-rename", "");
    std::fs::rename(env.path("notes/old/b.md"), env.path("notes/new-b.md")).unwrap();
    let outcome = env.run("nas").await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    assert_eq!(
        (
            outcome["summary"]["pushed"].clone(),
            outcome["summary"]["deletedRemote"].clone()
        ),
        (json!(1), json!(1))
    );
    assert!(env.read("remote/new-b.md").is_some() && env.read("remote/old/b.md").is_none());
}

/// Review #329 m2: when the move falls back to an upload and a delete, a skipped upload keeps
/// the remote's copy at the old path (in backup mode it is the only copy there).
#[tokio::test]
async fn a_move_fallback_never_deletes_the_source_when_the_upload_was_skipped() {
    let env = Env::new("");
    let big = "x".repeat(2048);
    env.write("notes/old/c.md", &big);
    env.target("nas", "backup", "remote").await;
    env.run("nas").await;
    env.write("remote/.no-rename", "");
    // The new path is taken there when we upload: the upload is refused.
    env.write("remote/.race", "new-c.md\n");
    std::fs::rename(env.path("notes/old/c.md"), env.path("notes/new-c.md")).unwrap();
    let outcome = env.run("nas").await;
    assert_eq!(outcome["summary"]["deletedRemote"], 0, "{outcome}");
    assert_eq!(env.read("remote/old/c.md").unwrap(), big);
}

#[tokio::test]
async fn a_pull_over_25_mib_is_skipped_and_listed() {
    let env = Env::new("");
    env.target("nas", "sync", "remote").await;
    let big = vec![b'x'; 25 * 1024 * 1024 + 1];
    std::fs::write(env.path("remote/big.pdf"), big).unwrap();
    env.write("remote/small.md", "s");
    let outcome = env.run("nas").await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    assert_eq!(
        outcome["summary"]["skipped"],
        json!([{ "path": "big.pdf", "reason": "too-large" }])
    );
    assert!(env.read("notes/small.md").is_some() && !env.path("notes/big.pdf").exists());
}

#[tokio::test]
async fn one_two_way_source_any_number_of_backups() {
    let env = Env::new("");
    env.target("nas", "sync", "remote").await;
    env.target("copy1", "backup", "other").await;
    env.target("copy2", "backup", "other").await;
    let body =
        json!({ "id": "two", "kind": "folder", "mode": "sync", "settings": { "folder": "/srv" } });
    let (status, error) = env.call(Method::POST, TARGETS, Some(body)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(error["error"].as_str().unwrap().contains("nas"), "{error}");
    // Nor by switching a backup to two-way.
    let (status, _) = env
        .call(
            Method::PATCH,
            &format!("{TARGETS}/copy1"),
            Some(json!({ "mode": "sync" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn secrets_are_write_only_bound_to_their_origin_and_go_with_the_target() {
    let env = Env::new("");
    env.write("remote/.password", "hunter22-secret");
    let folder = env.path("remote").display().to_string();
    let body = json!({
        "id": "nas", "kind": "folder", "mode": "sync",
        "settings": { "folder": folder, "url": "https://a.example" },
        "secrets": { "password": "hunter22-secret" },
    });
    let (status, target) = env.call(Method::POST, TARGETS, Some(body)).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(target["secrets"], json!({ "password": { "set": true } }));
    assert_eq!(env.run("nas").await["status"], "ok");
    for answer in [
        env.call(Method::GET, TARGETS, None).await.1,
        env.call(
            Method::POST,
            &format!("{TARGETS}/nas/probe"),
            Some(json!({})),
        )
        .await
        .1,
    ] {
        assert!(!answer.to_string().contains("hunter22"), "{answer}");
    }
    let fm_toml = env.read("data/fluffmind.toml").unwrap();
    assert!(!fm_toml.contains("hunter22"), "{fm_toml}");

    // Another origin: the secret stays behind, the run is signed out (and never retried).
    let (_, target) = env
        .call(
            Method::PATCH,
            &format!("{TARGETS}/nas"),
            Some(json!({ "settings": { "url": "https://b.example" } })),
        )
        .await;
    assert_eq!(target["secrets"]["password"]["set"], false, "{target}");
    let outcome = env.run("nas").await;
    assert_eq!(outcome["status"], "signed-out", "{outcome}");
    let builds = env.read("remote/.builds").unwrap();
    let last = builds.lines().last().unwrap();
    assert_eq!(last, "https://b.example\t", "{builds}");

    // Removing the target drops its state and credentials: the same id starts blank.
    let (status, _) = env
        .call(Method::DELETE, &format!("{TARGETS}/nas"), Some(json!({})))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!env
        .read("data/fluffmind.toml")
        .unwrap()
        .contains("[[vaults.sync]]"));
    let body = json!({
        "id": "nas", "kind": "folder", "mode": "sync",
        "settings": { "folder": folder, "url": "https://a.example" },
    });
    let (_, target) = env.call(Method::POST, TARGETS, Some(body)).await;
    assert_eq!(target["secrets"]["password"]["set"], false);
    assert_eq!(target["status"]["status"], "never");
}

#[tokio::test]
async fn targets_of_a_module_that_is_off_are_absent() {
    let env = Env::new("");
    env.target("nas", "sync", "remote").await;
    let (status, _) = env
        .call(
            Method::PUT,
            "/api/vaults/notes/modules/folder",
            Some(json!({ "enabled": false })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    for (method, uri) in [
        (Method::GET, TARGETS.to_string()),
        (Method::POST, format!("{TARGETS}/nas/run")),
        (Method::GET, format!("{TARGETS}/nas/conflicts")),
        (Method::DELETE, format!("{TARGETS}/nas")),
    ] {
        let (status, _) = env.call(method, &uri, Some(json!({}))).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }
    // The entry stays in the file, inactive.
    assert!(env
        .read("data/fluffmind.toml")
        .unwrap()
        .contains("[[vaults.sync]]"));
}

#[tokio::test]
async fn settings_follow_the_module_schema() {
    let env = Env::new("");
    for body in [
        json!({ "id": "x", "kind": "folder", "mode": "sync", "settings": {} }),
        json!({ "id": "x", "kind": "folder", "mode": "both", "settings": { "folder": "/a" } }),
        json!({ "id": "x", "kind": "folder", "mode": "sync", "settings": { "folder": "/a", "nope": 1 } }),
        json!({ "id": "x", "kind": "folder", "mode": "sync", "settings": { "folder": "/a", "password": "p" } }),
        json!({ "id": "x", "kind": "folder", "mode": "sync", "settings": { "folder": "/a", "url": "ftp://a" } }),
        json!({ "id": "x", "kind": "folder", "mode": "sync", "settings": { "folder": "/a" }, "interval": 0 }),
        json!({ "id": "../x", "kind": "folder", "mode": "sync", "settings": { "folder": "/a" } }),
    ] {
        let (status, _) = env.call(Method::POST, TARGETS, Some(body.clone())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
    let body = json!({ "id": "x", "kind": "s3", "mode": "sync", "settings": {} });
    assert_eq!(
        env.call(Method::POST, TARGETS, Some(body)).await.0,
        StatusCode::NOT_FOUND
    );
}

/// Solo (ADR-031 § 3, Q11a): `https` to any host, a LAN one included; `http` to a literal
/// loopback IP only.
#[tokio::test]
async fn solo_targets_name_https_anywhere_and_http_on_loopback_only() {
    let env = Env::new("");
    let folder = env.path("remote").display().to_string();
    let cases = [
        ("https://192.168.1.10:5006", StatusCode::CREATED),
        ("https://nas.local", StatusCode::CREATED),
        ("http://127.0.0.1:9000", StatusCode::CREATED),
        ("http://[::1]:9000", StatusCode::CREATED),
        ("http://192.168.1.10:9000", StatusCode::BAD_REQUEST),
        ("http://localhost:9000", StatusCode::BAD_REQUEST),
        ("http://nas.local", StatusCode::BAD_REQUEST),
    ];
    for (n, (url, want)) in cases.into_iter().enumerate() {
        let body = json!({
            "id": format!("t{n}"), "kind": "folder", "mode": "backup",
            "settings": { "folder": folder, "url": url },
        });
        let (status, answer) = env.call(Method::POST, TARGETS, Some(body)).await;
        assert_eq!(status, want, "{url}: {answer}");
    }
}

/// Review #329 (1): a file that cannot be read is unknown, never deleted anywhere.
#[cfg(unix)]
#[tokio::test]
async fn an_unreadable_local_file_is_never_read_as_a_delete() {
    use std::os::unix::fs::PermissionsExt;
    let env = Env::new("");
    env.target("nas", "sync", "remote").await;
    env.write("notes/a.md", "a");
    env.write("notes/b.md", "b");
    env.run("nas").await;
    // Rewritten by another tool as 0000: listed, but its new bytes cannot be read.
    env.write("notes/a.md", "a, rewritten elsewhere");
    let a = env.path("notes/a.md");
    std::fs::set_permissions(&a, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read(&a).is_ok() {
        // Root reads anything: nothing to test here.
        std::fs::set_permissions(&a, std::fs::Permissions::from_mode(0o644)).unwrap();
        return;
    }
    let outcome = env.run("nas").await;
    std::fs::set_permissions(&a, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(outcome["status"], "error", "{outcome}");
    assert_eq!(outcome["summary"]["deletedRemote"], 0, "{outcome}");
    assert_eq!(outcome["summary"]["errors"][0]["path"], "a.md", "{outcome}");
    assert_eq!(env.read("remote/a.md").unwrap(), "a");
    // Readable again: the edit goes up.
    assert_eq!(env.run("nas").await["status"], "ok");
    assert_eq!(env.read("remote/a.md").unwrap(), "a, rewritten elsewhere");
}

/// Review #329 (2): a confirm holds for the plan that was shown only.
#[tokio::test]
async fn a_confirm_applies_the_plan_it_was_shown_only() {
    let env = Env::new("");
    env.target("nas", "sync", "remote").await;
    for n in 0..4 {
        env.write(&format!("notes/{n}.md"), "x");
    }
    env.run("nas").await;
    // Nothing waits for a confirm: 409.
    let (status, _) = env.confirm_plan("nas", "anything").await;
    assert_eq!(status, StatusCode::CONFLICT);
    for n in 0..3 {
        std::fs::remove_file(env.path(&format!("remote/{n}.md"))).unwrap();
    }
    let outcome = env.run("nas").await;
    assert_eq!(outcome["status"], "paused", "{outcome}");
    assert_eq!(outcome["summary"]["plan"]["deleteLocal"], 3);
    let shown = env.shown_plan("nas").await;
    let (status, _) = env.confirm_plan("nas", "not-that-plan").await;
    assert_eq!(status, StatusCode::CONFLICT);
    // The share now answers empty: the confirmed plan no longer holds, nothing is deleted.
    std::fs::remove_file(env.path("remote/3.md")).unwrap();
    let (status, outcome) = env.confirm_plan("nas", &shown).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(outcome["status"], "paused", "{outcome}");
    assert_eq!(outcome["summary"]["planChanged"], true);
    assert_eq!(outcome["summary"]["plan"]["deleteLocal"], 4);
    assert_eq!(files(&env.path("notes")).len(), 4);
    // The new plan, confirmed as shown, applies.
    assert_eq!(env.confirm("nas").await["status"], "ok");
    assert!(files(&env.path("notes")).is_empty());
}

/// Review #329 (3): an upload never replaces a file the listing did not show.
#[tokio::test]
async fn a_new_upload_never_replaces_a_file_that_appeared_there() {
    let env = Env::new("");
    env.target("nas", "sync", "remote").await;
    env.write("notes/seed.md", "seed");
    env.run("nas").await;
    // Another device creates `new.md` between our listing and our upload.
    env.write("remote/.race", "new.md\n");
    env.write("notes/new.md", "mine\n");
    let outcome = env.run("nas").await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    assert_eq!(
        outcome["summary"]["skipped"],
        json!([{ "path": "new.md", "reason": "changed-remotely" }])
    );
    assert_eq!(env.read("remote/new.md").unwrap(), "from another device\n");
    // The next run sees both: a conflict, nothing lost.
    std::fs::remove_file(env.path("remote/.race")).unwrap();
    let outcome = env.run("nas").await;
    assert_eq!(outcome["summary"]["conflicts"], 1, "{outcome}");
    assert_eq!(env.read("notes/new.md").unwrap(), "mine\n");
    let copy = files(&env.path("notes"))
        .into_iter()
        .find(|f| f.starts_with("new.conflict-nas-"))
        .unwrap();
    assert_eq!(
        env.read(&format!("notes/{copy}")).unwrap(),
        "from another device\n"
    );

    // A case-insensitive remote: `Note.md` and `note.md` are one file there. The second never
    // replaces the first, and neither is deleted here.
    env.write("remote/.fold-case", "");
    env.write("notes/Note.md", "upper");
    env.write("notes/note.md", "lower");
    for _ in 0..2 {
        let outcome = env.run("nas").await;
        assert_eq!(outcome["summary"]["deletedLocal"], 0, "{outcome}");
        let skipped = outcome["summary"]["skipped"].as_array().unwrap();
        assert_eq!(skipped.len(), 1, "{outcome}");
        // m4: the reason tells the user to rename one of them.
        assert_eq!(skipped[0]["reason"], "name-taken", "{outcome}");
    }
    assert_eq!(env.read("notes/Note.md").unwrap(), "upper");
    assert_eq!(env.read("notes/note.md").unwrap(), "lower");
    let there: Vec<String> = files(&env.path("remote"))
        .into_iter()
        .filter(|f| f.eq_ignore_ascii_case("note.md"))
        .collect();
    assert_eq!(there.len(), 1, "{there:?}");
}
