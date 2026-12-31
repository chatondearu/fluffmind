//! The sync engine against the `folder` test backend, through the routes (ADR-031 § 2–3,
//! PRD-050, card sync-1): both modes, conflicts, the delete guard, the first-run dry run, a
//! partial listing, a location change, moves, the 25 MiB cap, credentials and their origin.

use std::path::{Path, PathBuf};
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use fluffmind_server::config::load_entries;
use fluffmind_server::server::{router_with_handle, Config, Handle};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

struct Env {
    _root: tempfile::TempDir,
    base: PathBuf,
    app: Router,
    handle: Handle,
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
        let (app, handle) = router_with_handle(Config {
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
            handle,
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

    /// Adds encrypted target `id` on the folder `at` (any absolute path: another env's remote).
    async fn sealed_target(&self, id: &str, mode: &str, at: &Path) -> (StatusCode, Value) {
        let body = json!({
            "id": id, "kind": "folder", "mode": mode, "encrypt": true,
            "settings": { "folder": at.display().to_string() },
        });
        self.call(Method::POST, TARGETS, Some(body)).await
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

/// The Android app's runs on open and on leave (card android-6).
#[tokio::test]
async fn sync_all_runs_every_target_retries_a_failed_one_and_leaves_a_stopped_one() {
    let env = Env::new("");
    env.write("notes/a.md", "# A\n");
    env.target("nas", "sync", "remote").await;
    env.target("copy", "backup", "other").await;
    env.target("late", "backup", "late").await;
    env.handle.sync_all().await;
    assert_eq!(files(&env.path("remote")), ["a.md"]);
    assert_eq!(files(&env.path("other")), ["a.md"]);

    // `late`'s folder exists now: its failure's backoff (10 min) does not hold it.
    std::fs::create_dir_all(env.path("late")).unwrap();
    env.write("remote/b.md", "# B\n");
    env.handle.sync_all().await;
    assert_eq!(env.read("notes/b.md").unwrap(), "# B\n");
    assert!(files(&env.path("late")).contains(&"a.md".to_string()));

    // A refused target stays stopped, though the refusal is gone.
    env.write("late/.forbidden", "");
    env.handle.sync_all().await;
    std::fs::remove_file(env.path("late/.forbidden")).unwrap();
    env.write("notes/c.md", "# C\n");
    env.handle.sync_all().await;
    assert!(env.read("remote/c.md").is_some());
    assert!(env.read("late/c.md").is_none());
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

/// ADR-036 § 6, 7: a delete made by a target is in Recently deleted, whatever the file.
#[tokio::test]
async fn a_sync_delete_is_trashed_downloaded_and_restored() {
    let env = Env::new("content_roots = [\"docs\"]\n");
    env.target("nas", "sync", "remote").await;
    env.write("notes/board/plan.canvas", "{}");
    env.write("notes/board/other.canvas", "1");
    env.write("notes/board/third.canvas", "2");
    env.run("nas").await;
    std::fs::remove_file(env.path("remote/board/plan.canvas")).unwrap();
    let outcome = env.run("nas").await;
    assert_eq!(outcome["summary"]["deletedLocal"], 1, "{outcome}");
    assert!(env.read("notes/board/plan.canvas").is_none());

    let (status, list) = env.call(Method::GET, "/api/trash", None).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    let entry = &list["entries"][0];
    assert_eq!(
        (&entry["kind"], &entry["origin"]),
        (&json!("file"), &json!("sync nas"))
    );
    let uri = format!("/api/trash/{}/files/board/plan.canvas", entry["id"]);
    let request = Request::builder().uri(uri).body(Body::empty()).unwrap();
    let response = env.app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["content-disposition"], "attachment");
    assert_eq!(
        response.headers()["content-type"],
        "application/octet-stream"
    );

    // Outside the content roots: only the sync guards allow it.
    let uri = format!("/api/trash/{}/restore", entry["id"]);
    let (status, done) = env.call(Method::POST, &uri, Some(json!({}))).await;
    assert_eq!(status, StatusCode::OK, "{done}");
    assert_eq!(env.read("notes/board/plan.canvas").unwrap(), "{}");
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

const KEY: &str = "/api/vaults/notes/sync/key";

/// The vault's new key, answered this once.
async fn new_key(env: &Env) -> String {
    let (status, key) = env.call(Method::POST, KEY, Some(json!({}))).await;
    assert_eq!(status, StatusCode::CREATED, "{key}");
    key["identity"].as_str().unwrap().to_string()
}

fn is_age(path: &Path) -> bool {
    std::fs::read(path)
        .unwrap()
        .starts_with(b"age-encryption.org/v1")
}

/// Card sync-5: `.age` names and ciphertext on the remote, a second device with the imported
/// key reads it, one without it (or with another key) refuses and writes nothing.
#[tokio::test]
async fn an_encrypted_target_round_trips_and_needs_the_vault_key() {
    let a = Env::new("");
    // No key yet: an encrypted target is refused.
    let (status, body) = a.sealed_target("nas", "sync", &a.path("remote")).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(
        a.call(Method::GET, KEY, None).await.1,
        json!({ "set": false })
    );
    let identity = new_key(&a).await;
    assert!(identity.starts_with("AGE-SECRET-KEY-1"), "{identity}");
    // Answered once: never again, never in the target list.
    let (_, key) = a.call(Method::GET, KEY, None).await;
    assert_eq!(key["set"], true);
    assert!(key["recipient"].as_str().unwrap().starts_with("age1"));
    assert!(!key.to_string().contains(&identity));
    let (status, _) = a.call(Method::POST, KEY, Some(json!({}))).await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (status, body) = a.sealed_target("nas", "sync", &a.path("remote")).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["encrypt"], true);
    a.write("notes/a.md", "# A\n");
    a.write("notes/img/p.png", "\u{89}PNG");
    assert_eq!(a.run("nas").await["status"], "ok");
    assert_eq!(files(&a.path("remote")), ["a.md.age", "img/p.png.age"]);
    assert!(is_age(&a.path("remote/a.md.age")));
    assert!(is_age(&a.path("remote/img/p.png.age")));
    let (_, list) = a.call(Method::GET, TARGETS, None).await;
    assert!(!list.to_string().contains(&identity));

    // A second device with the imported key syncs the same copy, both ways.
    let b = Env::new("");
    let (status, body) = b
        .call(
            Method::POST,
            KEY,
            Some(json!({ "identity": "AGE-SECRET-KEY-1nope" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, body) = b
        .call(Method::POST, KEY, Some(json!({ "identity": identity })))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert!(body.get("identity").is_none(), "{body}");
    assert_eq!(body["recipient"], key["recipient"]);
    b.sealed_target("nas", "sync", &a.path("remote")).await;
    assert_eq!(b.run("nas").await["status"], "ok");
    assert_eq!(b.read("notes/a.md").unwrap(), "# A\n");
    b.write("notes/a.md", "# A, edited on b\n");
    assert_eq!(b.run("nas").await["status"], "ok");
    assert!(is_age(&a.path("remote/a.md.age")));
    assert_eq!(a.run("nas").await["status"], "ok");
    assert_eq!(a.read("notes/a.md").unwrap(), "# A, edited on b\n");

    // A device with another key: the run stops before anything is read or written.
    let c = Env::new("");
    new_key(&c).await;
    c.write("notes/c.md", "c\n");
    c.sealed_target("nas", "sync", &a.path("remote")).await;
    let before = files(&a.path("remote"));
    let outcome = c.run("nas").await;
    assert_eq!(outcome["status"], "error", "{outcome}");
    assert!(
        outcome["error"].as_str().unwrap().contains("key"),
        "{outcome}"
    );
    assert_eq!(files(&c.path("notes")), ["c.md"]);
    assert_eq!(files(&a.path("remote")), before);
    // Its key goes only while no target encrypts with it.
    let (status, _) = c.call(Method::DELETE, KEY, Some(json!({}))).await;
    assert_eq!(status, StatusCode::CONFLICT);
    c.call(Method::DELETE, &format!("{TARGETS}/nas"), Some(json!({})))
        .await;
    let (status, _) = c.call(Method::DELETE, KEY, Some(json!({}))).await;
    assert_eq!(status, StatusCode::OK);
}

/// O1a: the key is the vault's: a target removed and added again, or a second one, reads the
/// existing copy without an import. A corrupt object is listed, never written.
#[tokio::test]
async fn the_key_outlives_a_target_and_a_corrupt_object_is_never_written() {
    let env = Env::new("");
    new_key(&env).await;
    env.sealed_target("nas", "sync", &env.path("remote")).await;
    env.write("notes/a.md", "# A\n");
    env.write("notes/b.md", "# B\n");
    env.run("nas").await;
    env.call(Method::DELETE, &format!("{TARGETS}/nas"), Some(json!({})))
        .await;
    assert_eq!(env.call(Method::GET, KEY, None).await.1["set"], true);
    std::fs::remove_file(env.path("notes/a.md")).unwrap();
    std::fs::remove_file(env.path("notes/b.md")).unwrap();
    let (status, _) = env
        .sealed_target("again", "sync", &env.path("remote"))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(env.run("again").await["status"], "ok");
    assert_eq!(env.read("notes/a.md").unwrap(), "# A\n");
    // A second target of the vault: a backup elsewhere, with the same key.
    env.sealed_target("b2", "backup", &env.path("other")).await;
    assert_eq!(env.run("b2").await["status"], "ok");
    assert_eq!(files(&env.path("other")), ["a.md.age", "b.md.age"]);

    // Rewritten there with bytes that do not open: listed, the local file stays.
    env.write("remote/a.md.age", "age-encryption.org/v1\n-> garbage\n");
    let outcome = env.run("again").await;
    assert_eq!(outcome["status"], "error", "{outcome}");
    assert_eq!(outcome["summary"]["errors"][0]["path"], "a.md", "{outcome}");
    assert_eq!(outcome["summary"]["pulled"], 0, "{outcome}");
    assert_eq!(env.read("notes/a.md").unwrap(), "# A\n");
}

async fn set_encrypt(env: &Env, id: &str, on: bool) -> (StatusCode, Value) {
    let uri = format!("{TARGETS}/{id}");
    env.call(Method::PATCH, &uri, Some(json!({ "encrypt": on })))
        .await
}

/// T1a (owner, 2026-12-14): turning encryption on re-uploads every synced file as `.age` after a
/// confirm (the old-form deletes pass the mass-delete guard), then deletes the plain copies it
/// had synced; a copy edited there is left and listed. Turning it off does the same the other
/// way.
#[tokio::test]
async fn toggling_encryption_reuploads_then_deletes_the_old_form() {
    let env = Env::new("");
    env.write("notes/a.md", "a");
    env.write("notes/b.md", "b");
    env.write("notes/c.md", "c");
    env.target("nas", "sync", "remote").await;
    assert_eq!(env.run("nas").await["status"], "ok");
    assert_eq!(files(&env.path("remote")), ["a.md", "b.md", "c.md"]);

    // On: no key yet, refused; with it, paused until confirmed (3 old-form deletes).
    assert_eq!(set_encrypt(&env, "nas", true).await.0, StatusCode::CONFLICT);
    new_key(&env).await;
    let (status, target) = set_encrypt(&env, "nas", true).await;
    assert_eq!(status, StatusCode::OK, "{target}");
    assert_eq!(target["encrypt"], true);
    // Undone before any run: nothing staged stays; then on again.
    assert_eq!(set_encrypt(&env, "nas", false).await.0, StatusCode::OK);
    assert_eq!(env.run("nas").await["status"], "ok");
    assert_eq!(files(&env.path("remote")), ["a.md", "b.md", "c.md"]);
    assert_eq!(set_encrypt(&env, "nas", true).await.0, StatusCode::OK);
    // Edited there meanwhile: that copy is left.
    env.write("remote/c.md", "c, edited on the NAS");
    let outcome = env.run("nas").await;
    assert_eq!(outcome["status"], "paused", "{outcome}");
    assert_eq!(outcome["summary"]["plan"]["upload"], 3, "{outcome}");
    assert_eq!(outcome["summary"]["plan"]["deleteRemote"], 3, "{outcome}");
    assert_eq!(files(&env.path("remote")), ["a.md", "b.md", "c.md"]);
    // Once a run started applying it, a second toggle waits for it.
    let (status, body) = set_encrypt(&env, "nas", false).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["reason"], "reform-pending");
    let outcome = env.confirm("nas").await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    assert_eq!(outcome["summary"]["pushed"], 3, "{outcome}");
    assert_eq!(outcome["summary"]["deletedRemote"], 2, "{outcome}");
    assert_eq!(
        outcome["summary"]["skipped"],
        json!([{ "path": "c.md", "reason": "old-form-changed" }])
    );
    assert_eq!(
        files(&env.path("remote")),
        ["a.md.age", "b.md.age", "c.md", "c.md.age"]
    );
    assert!(is_age(&env.path("remote/a.md.age")));
    assert_eq!(env.read("notes/c.md").unwrap(), "c");
    // Later runs keep it left and listed, never an O2a error, never pulled.
    let outcome = env.run("nas").await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    assert_eq!(
        outcome["summary"]["skipped"][0]["reason"],
        "old-form-changed"
    );
    assert_eq!(env.read("remote/c.md").unwrap(), "c, edited on the NAS");

    // Off: the `.age` copies go once the plain ones are back; the edited plain `c.md` left
    // there earlier is a plain remote file again (a first-run conflict with ours, nothing lost).
    let (status, target) = set_encrypt(&env, "nas", false).await;
    assert_eq!(status, StatusCode::OK, "{target}");
    let outcome = env.run("nas").await;
    // A remote file there again: a first run, so a dry run rather than a pause.
    assert_eq!(outcome["status"], "dry-run", "{outcome}");
    assert_eq!(outcome["summary"]["plan"]["deleteRemote"], 3, "{outcome}");
    assert_eq!(outcome["summary"]["plan"]["conflicts"], 1, "{outcome}");
    let outcome = env.confirm("nas").await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    assert_eq!(outcome["summary"]["deletedRemote"], 3, "{outcome}");
    let remote = files(&env.path("remote"));
    assert!(remote.iter().all(|f| !f.ends_with(".age")), "{remote:?}");
    assert_eq!(env.read("remote/a.md").unwrap(), "a");
    assert_eq!(env.read("notes/c.md").unwrap(), "c");
    let notes = files(&env.path("notes"));
    assert!(
        notes.iter().any(|f| f.starts_with("c.conflict-nas-")),
        "{notes:?}"
    );
}

/// The old-form deletes are counted by the mass-delete guard: a toggle whose confirm was for
/// another plan stops again (`planChanged`), nothing deleted.
#[tokio::test]
async fn the_old_form_deletes_wait_for_their_own_confirm() {
    let env = Env::new("");
    env.write("notes/a.md", "a");
    env.target("nas", "backup", "remote").await;
    assert_eq!(env.run("nas").await["status"], "ok");
    new_key(&env).await;
    assert_eq!(set_encrypt(&env, "nas", true).await.0, StatusCode::OK);
    let outcome = env.run("nas").await;
    assert_eq!(outcome["status"], "paused", "{outcome}");
    let plan = outcome["summary"]["planId"].as_str().unwrap().to_string();
    env.write("notes/b.md", "b");
    let (status, outcome) = env.confirm_plan("nas", &plan).await;
    assert_eq!(status, StatusCode::OK, "{outcome}");
    assert_eq!(outcome["status"], "paused", "{outcome}");
    assert_eq!(outcome["summary"]["planChanged"], true, "{outcome}");
    assert_eq!(files(&env.path("remote")), ["a.md"]);
    env.confirm("nas").await;
    assert_eq!(files(&env.path("remote")), ["a.md.age", "b.md.age"]);
}

/// Review of #336 (round 4): a synced file the run cannot read after a toggle (here grown past
/// the 25 MiB cap) is still in the vault: its old-form copy, the only remote copy, stays.
#[tokio::test]
async fn an_old_form_copy_stays_while_its_file_cannot_be_reuploaded() {
    let env = Env::new("");
    env.write("notes/a.md", "a");
    env.write("notes/big.pdf", "small for now");
    env.target("nas", "sync", "remote").await;
    assert_eq!(env.run("nas").await["status"], "ok");
    std::fs::write(env.path("notes/big.pdf"), vec![b'x'; 25 * 1024 * 1024 + 1]).unwrap();
    new_key(&env).await;
    assert_eq!(set_encrypt(&env, "nas", true).await.0, StatusCode::OK);
    assert_eq!(env.run("nas").await["status"], "paused");
    let outcome = env.confirm("nas").await;
    assert_eq!(outcome["summary"]["deletedRemote"], 1, "{outcome}");
    assert_eq!(files(&env.path("remote")), ["a.md.age", "big.pdf"]);
    assert_eq!(env.read("remote/big.pdf").unwrap(), "small for now");
}

/// Review of #336 (round 6): a copy left by one change of encryption stays left when the next
/// change is undone before any run (on, off, on): skipped and listed, never an O2a error.
#[tokio::test]
async fn undoing_a_toggle_keeps_the_copies_left_before_it() {
    let env = Env::new("");
    env.write("notes/a.md", "a");
    env.write("notes/c.md", "c");
    env.target("nas", "sync", "remote").await;
    assert_eq!(env.run("nas").await["status"], "ok");
    new_key(&env).await;
    assert_eq!(set_encrypt(&env, "nas", true).await.0, StatusCode::OK);
    env.write("remote/c.md", "c, edited on the NAS");
    assert_eq!(env.run("nas").await["status"], "paused");
    env.confirm("nas").await;
    assert_eq!(set_encrypt(&env, "nas", false).await.0, StatusCode::OK);
    assert_eq!(set_encrypt(&env, "nas", true).await.0, StatusCode::OK);
    let outcome = env.run("nas").await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    assert_eq!(
        outcome["summary"]["skipped"],
        json!([{ "path": "c.md", "reason": "old-form-changed" }]),
        "{outcome}"
    );
    assert_eq!(outcome["summary"]["errors"], json!([]), "{outcome}");
    assert_eq!(files(&env.path("remote")), ["a.md.age", "c.md", "c.md.age"]);
    assert_eq!(env.read("remote/c.md").unwrap(), "c, edited on the NAS");
}

/// Review of #336 (round 5, minor 2): an old-form copy gone from the remote (deleted there, or
/// by a run cut before it settled, where WebDAV answers 412 to an `If-Match` on a missing file)
/// is settled from the listing, never listed as changed.
#[tokio::test]
async fn an_old_form_copy_gone_from_the_remote_is_settled() {
    let env = Env::new("");
    env.write("notes/c.md", "c");
    env.target("nas", "sync", "remote").await;
    assert_eq!(env.run("nas").await["status"], "ok");
    new_key(&env).await;
    assert_eq!(set_encrypt(&env, "nas", true).await.0, StatusCode::OK);
    env.write("remote/c.md", "c, edited on the NAS");
    assert_eq!(env.run("nas").await["status"], "paused");
    let outcome = env.confirm("nas").await;
    assert_eq!(
        outcome["summary"]["skipped"][0]["reason"],
        "old-form-changed"
    );
    std::fs::remove_file(env.path("remote/c.md")).unwrap();
    let outcome = env.run("nas").await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    assert_eq!(outcome["summary"]["skipped"], json!([]), "{outcome}");
    let outcome = env.run("nas").await;
    assert_eq!(outcome["summary"]["skipped"], json!([]), "{outcome}");
}

/// Review of #336 (round 5): copies staged by a toggle belong to the location they were synced
/// to. The target moved elsewhere before its next run: nothing there is deleted or listed.
#[tokio::test]
async fn staged_old_form_copies_stay_behind_when_the_target_moves() {
    let env = Env::new("");
    env.write("notes/a.md", "a");
    env.target("nas", "backup", "remote").await;
    assert_eq!(env.run("nas").await["status"], "ok");
    new_key(&env).await;
    assert_eq!(set_encrypt(&env, "nas", true).await.0, StatusCode::OK);
    // The new folder holds an identical plain copy this target never wrote.
    env.write("elsewhere/a.md", "a");
    let folder = env.path("elsewhere").display().to_string();
    let uri = format!("{TARGETS}/nas");
    let body = json!({ "settings": { "folder": folder } });
    let (status, answer) = env.call(Method::PATCH, &uri, Some(body)).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let outcome = env.run("nas").await;
    let outcome = match outcome["status"].as_str() {
        Some("ok") => outcome,
        _ => env.confirm("nas").await,
    };
    assert_eq!(outcome["status"], "ok", "{outcome}");
    assert_eq!(outcome["summary"]["deletedRemote"], 0, "{outcome}");
    assert!(
        outcome["summary"]["skipped"]
            .as_array()
            .is_none_or(|s| s.is_empty()),
        "{outcome}"
    );
    assert_eq!(env.read("elsewhere/a.md").unwrap(), "a");
    assert_eq!(files(&env.path("remote")), ["a.md"]);
}

/// The 25 MiB cap applies to plaintext both ways: a file its uploader may send (exactly 25 MiB,
/// a larger ciphertext) is pulled by the other device, never skipped for the `age` overhead.
#[tokio::test]
async fn an_encrypted_file_at_the_cap_is_pulled_elsewhere() {
    let a = Env::new("");
    let identity = new_key(&a).await;
    a.sealed_target("nas", "sync", &a.path("remote")).await;
    let big = vec![b'x'; 25 * 1024 * 1024];
    std::fs::write(a.path("notes/big.pdf"), &big).unwrap();
    assert_eq!(a.run("nas").await["summary"]["pushed"], 1);
    assert!(
        std::fs::metadata(a.path("remote/big.pdf.age"))
            .unwrap()
            .len()
            > big.len() as u64
    );

    let b = Env::new("");
    b.call(Method::POST, KEY, Some(json!({ "identity": identity })))
        .await;
    b.sealed_target("nas", "sync", &a.path("remote")).await;
    let outcome = b.run("nas").await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    let skipped = outcome["summary"]["skipped"].as_array();
    assert!(skipped.is_none_or(Vec::is_empty), "{outcome}");
    assert_eq!(std::fs::read(b.path("notes/big.pdf")).unwrap(), big);
}

/// O2a: on an encrypted two-way target a plain remote file stays there, is never pulled and is
/// listed; a backup leaves it alone.
#[tokio::test]
async fn a_plain_remote_file_is_left_and_listed() {
    let env = Env::new("");
    new_key(&env).await;
    env.sealed_target("nas", "sync", &env.path("remote")).await;
    env.write("notes/a.md", "# A\n");
    env.run("nas").await;
    env.write("remote/plain.md", "written by another tool\n");
    let outcome = env.run("nas").await;
    assert_eq!(outcome["status"], "error", "{outcome}");
    assert_eq!(
        outcome["summary"]["errors"][0]["path"], "plain.md",
        "{outcome}"
    );
    assert!(env.read("notes/plain.md").is_none());
    assert_eq!(
        env.read("remote/plain.md").unwrap(),
        "written by another tool\n"
    );

    // A backup into the same folder (a first run into a copy: confirmed) leaves it alone.
    env.sealed_target("b2", "backup", &env.path("remote")).await;
    assert_eq!(env.run("b2").await["status"], "dry-run");
    let outcome = env.confirm("b2").await;
    assert_eq!(outcome["status"], "ok", "{outcome}");
    assert_eq!(outcome["summary"]["errors"], json!([]), "{outcome}");
    assert_eq!(
        env.read("remote/plain.md").unwrap(),
        "written by another tool\n"
    );
}
