//! `fluffmind migrate-from-v1` (PLAN-043 R7) on a fixture: a v1 `pg_dump` and the workspace
//! folders. The dry run is what apply does, a second apply changes nothing, no file is ever
//! removed, and a set-password link opens the migrated account.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use fluffmind_server::auth::hash_secret;
use fluffmind_server::config::{load_auth, load_entries, Auth, VaultEntry};
use fluffmind_server::migrate::{apply, plan, Change, Source};
use fluffmind_server::server::{router, Config};
use fluffmind_server::snapshot::GitMode;
use fluffmind_server::team::issue_password_link;
use http_body_util::BodyExt;
use serde_json::json;
use tower::ServiceExt;

const DUMP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/v1-dump.sql");

struct Fixture {
    _root: tempfile::TempDir,
    root: PathBuf,
    data: PathBuf,
    source: Source,
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Workspaces acme (git-live, GitHub App, drafts) and beta (mesh-live, content roots); gamma
/// has no folder. The auth-off vault has a repository with a remote. The data dir already
/// holds a PIN lock and two entries with relative paths, one inside the data dir.
fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let data = root.join("data");
    let acme = root.join("ws/o_acme");
    std::fs::create_dir_all(acme.join(".git")).unwrap();
    write(&acme.join("a.md"), "# a\n");
    write(&acme.join("same.md"), "# same\n");
    write(
        &acme.join("writers/device/solo/a.md"),
        "# a, edited on the laptop\n",
    );
    write(&acme.join("writers/device/solo/new.md"), "# new\n");
    write(&acme.join("writers/user/u_bob/same.md"), "# same\n");
    write(&acme.join("writers/agent/t1/notes/deep.md"), "# deep\n");
    write(&root.join("ws/o_beta/foam/x.md"), "# x\n");
    write(&root.join("vault/note.md"), "# note\n");
    write(
        &root.join("vault/.git/config"),
        "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = git@example.org:me/notes.git\n",
    );
    write(&root.join("legacy/old.md"), "# old\n");
    write(&data.join("inside/in.md"), "# in\n");
    let hash = hash_secret("123456").unwrap();
    write(
        &data.join("fluffmind.toml"),
        &format!("# my instance\n[auth]\nmode = \"pin\"\nhash = \"{hash}\"\n\n[[vaults]]\nid = \"legacy\"\npath = \"../legacy\"\n\n[[vaults]]\nid = \"inside\"\npath = \"inside\"\n"),
    );
    let source = Source {
        dump: Some(DUMP.into()),
        vault_path: Some(root.join("vault")),
        sync_mode: "git-live".into(),
        workspaces_root: Some(root.join("ws")),
        url: "https://notes.example.org/".into(),
    };
    Fixture {
        _root: dir,
        root,
        data,
        source,
    }
}

/// Every file under `dir` (`.git` and the data dir's database files aside) → its bytes.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(folder) = stack.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name == ".git" || name.starts_with("fluffmind.") {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else {
                out.insert(
                    path.strip_prefix(dir).unwrap().to_path_buf(),
                    std::fs::read(&path).unwrap(),
                );
            }
        }
    }
    out
}

fn rows(data: &Path, sql: &str) -> Vec<String> {
    let conn = rusqlite::Connection::open(data.join("fluffmind.db")).unwrap();
    let mut statement = conn.prepare(sql).unwrap();
    let rows = statement
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap();
    rows.map(Result::unwrap).collect()
}

#[test]
fn dry_run_is_what_apply_does_and_a_second_apply_changes_nothing() {
    let f = fixture();
    let toml = std::fs::read_to_string(f.data.join("fluffmind.toml")).unwrap();
    let before = files(&f.root);

    let dry = plan(&f.data, &f.source).unwrap();
    assert_eq!(files(&f.root), before, "a dry run writes nothing");
    assert!(
        !f.data.join("fluffmind.db").exists(),
        "not even the database"
    );
    assert_eq!(
        std::fs::read_to_string(f.data.join("fluffmind.toml")).unwrap(),
        toml
    );

    let applied = apply(&f.data, &f.source).unwrap();
    assert_eq!(applied.report, dry);
    assert_eq!(applied.report.to_string(), dry.to_string());
    let text = dry.to_string();

    // Vault entries: ids from the slugs, absolute paths, roots, Git mode, remote.
    let entries = load_entries(&f.data).unwrap();
    let entry = |id: &str| -> VaultEntry {
        entries
            .iter()
            .find(|e| e.id == id)
            .unwrap_or_else(|| panic!("{id}: {entries:?}"))
            .clone()
    };
    assert_eq!(entry("acme").path, f.root.join("ws/o_acme"));
    assert_eq!(entry("acme").git, GitMode::Sync);
    assert_eq!(entry("beta").content_roots, ["foam", "my notes"]);
    assert_eq!(entry("beta").git, GitMode::Off, "mesh-live never committed");
    assert_eq!(entry("default").path, f.root.join("vault"));
    assert_eq!(
        entry("default").git,
        GitMode::Sync,
        "its repository has a remote"
    );
    assert_eq!(entry("legacy").path, f.root.join("legacy"));
    assert!(
        entries.iter().all(|e| e.id != "gamma"),
        "no folder, no entry"
    );
    let toml = std::fs::read_to_string(f.data.join("fluffmind.toml")).unwrap();
    assert!(toml.starts_with("# my instance\n"), "{toml}");
    assert!(
        toml.contains("remote = \"https://github.com/o/acme.git\""),
        "{toml}"
    );
    assert!(!toml.contains("s3cret"), "{toml}");
    assert!(
        !toml.contains("path = \"../legacy\""),
        "relative paths are written absolute"
    );
    assert_eq!(
        load_auth(&f.data).unwrap(),
        Auth::Users,
        "the PIN gives way to accounts"
    );
    assert!(
        text.contains("the pin lock is replaced by accounts"),
        "{text}"
    );
    assert!(text.contains("vault \"inside\" cannot use"), "{text}");
    assert!(
        text.contains("Move the folder out of the data dir"),
        "{text}"
    );
    assert!(text.contains("vault gamma: folder"), "{text}");

    // Accounts, one team per organization, grants with the mapped roles.
    assert_eq!(
        rows(&f.data, "SELECT email || ' ' || name || ' ' || admin || disabled || IFNULL(hash, '-') FROM user ORDER BY email"),
        [
            "alice@example.org Alice Martin 10-",
            "bob@example.org Bob 00-",
            "carol@example.org carol 00-",
            "dave@example.org Dave 01-",
        ]
    );
    assert_eq!(
        rows(&f.data, "SELECT name FROM team ORDER BY name"),
        ["acme", "beta", "gamma"]
    );
    assert_eq!(
        rows(&f.data, "SELECT t.name || ' ' || u.email FROM team_member m JOIN team t ON t.id = m.team_id JOIN user u ON u.id = m.user_id ORDER BY 1"),
        [
            "acme alice@example.org",
            "acme bob@example.org",
            "acme carol@example.org",
            "beta bob@example.org",
            "beta dave@example.org",
            "gamma alice@example.org",
        ]
    );
    assert_eq!(
        rows(&f.data, "SELECT g.vault || ' ' || u.email || ' ' || g.role FROM \"grant\" g JOIN user u ON u.id = g.user_id ORDER BY 1"),
        [
            "acme alice@example.org owner",
            "acme bob@example.org write",
            "beta bob@example.org read",
            "beta dave@example.org write",
        ],
        "no grant on gamma: its folder is missing, so no entry"
    );
    assert!(
        text.contains("carol@example.org: v1 role \"member\" on acme gave no note access"),
        "{text}"
    );

    // What the operator must do by hand.
    assert_eq!(
        dry.needs_credential,
        [(
            "acme".to_string(),
            "https://github.com/o/acme.git".to_string()
        )]
    );
    assert_eq!(dry.reissue_tokens, [("acme".to_string(), 2)]);
    let emails: Vec<&str> = applied.links.iter().map(|(e, _)| e.as_str()).collect();
    assert_eq!(
        emails,
        ["alice@example.org", "bob@example.org", "carol@example.org"],
        "none for a disabled account"
    );
    for (_, link) in &applied.links {
        let token = link
            .strip_prefix("https://notes.example.org/password/")
            .unwrap();
        assert!(
            token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()),
            "{link}"
        );
    }

    // Drafts: moved where the canonical path was free, kept as a conflict copy where it
    // differed, left where it was equal; no file is gone and none changed.
    let after = files(&f.root);
    let acme = |rel: &str| {
        after
            .get(&PathBuf::from("ws/o_acme").join(rel))
            .map(|b| String::from_utf8_lossy(b).into_owned())
    };
    assert_eq!(acme("new.md").as_deref(), Some("# new\n"));
    assert_eq!(acme("notes/deep.md").as_deref(), Some("# deep\n"));
    assert_eq!(acme("a.md").as_deref(), Some("# a\n"));
    assert_eq!(
        acme("a.conflict-device-solo.md").as_deref(),
        Some("# a, edited on the laptop\n")
    );
    assert_eq!(
        acme("writers/user/u_bob/same.md").as_deref(),
        Some("# same\n")
    );
    assert_eq!(acme("writers/device/solo/a.md"), None, "moved, not copied");
    let mut was: Vec<&Vec<u8>> = before.values().collect();
    let mut now: Vec<&Vec<u8>> = after.values().collect();
    was.sort();
    now.sort();
    assert_eq!(was, now, "every file is still there, unchanged");
    let moves = dry
        .changes
        .iter()
        .filter(|c| matches!(c, Change::Move { .. }))
        .count();
    assert_eq!(moves, 3);

    // Idempotent: nothing left to do, nothing written.
    let toml = std::fs::read_to_string(f.data.join("fluffmind.toml")).unwrap();
    let again = apply(&f.data, &f.source).unwrap();
    assert!(again.report.changes.is_empty(), "{}", again.report);
    assert!(again.links.is_empty());
    assert_eq!(
        std::fs::read_to_string(f.data.join("fluffmind.toml")).unwrap(),
        toml
    );
    assert_eq!(files(&f.root), after);
    assert!(plan(&f.data, &f.source).unwrap().changes.is_empty());

    // A second apply prints no link: a lost one is re-issued by `fluffmind password-link`.
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_fluffmind"))
        .args(["password-link", "--user", "bob@example.org", "--url"])
        .arg("https://notes.example.org/")
        .arg("--data-dir")
        .arg(&f.data)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let link = String::from_utf8(output.stdout).unwrap();
    let token = link
        .trim_end()
        .strip_prefix("https://notes.example.org/password/")
        .unwrap();
    assert_eq!(token.len(), 64, "{link}");
    assert!(issue_password_link(&f.data, "dave@example.org")
        .unwrap_err()
        .contains("disabled"));
    assert!(issue_password_link(&f.data, "nobody@example.org")
        .unwrap_err()
        .contains("No account"));
}

#[test]
fn a_password_link_needs_team_mode() {
    let f = fixture();
    let err = issue_password_link(&f.data, "alice@example.org").unwrap_err();
    assert!(err.contains("auth mode \"users\""), "{err}");
}

#[test]
fn an_existing_vault_id_on_another_folder_is_kept_and_gets_no_grant() {
    let f = fixture();
    let elsewhere = f.root.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let toml = format!(
        "[[vaults]]\nid = \"acme\"\npath = \"{}\"\n",
        elsewhere.display()
    );
    std::fs::write(f.data.join("fluffmind.toml"), &toml).unwrap();
    let applied = apply(&f.data, &f.source).unwrap();
    let text = applied.report.to_string();
    assert!(
        text.contains("vault acme: fluffmind.toml already has this id"),
        "{text}"
    );
    assert_eq!(load_entries(&f.data).unwrap()[0].path, elsewhere);
    assert!(rows(&f.data, "SELECT vault FROM \"grant\" WHERE vault = 'acme'").is_empty());
    assert!(applied.report.reissue_tokens.is_empty(), "{text}");
    assert!(
        f.root.join("ws/o_acme/writers/device/solo/new.md").exists(),
        "the v1 folder is not touched"
    );
}

#[tokio::test]
async fn a_set_password_link_opens_the_migrated_account() {
    let f = fixture();
    // Without the entry the server refuses (inside the data dir), as the report says.
    std::fs::write(
        f.data.join("fluffmind.toml"),
        "[[vaults]]\nid = \"legacy\"\npath = \"../legacy\"\n",
    )
    .unwrap();
    let applied = apply(&f.data, &f.source).unwrap();
    let (email, link) = &applied.links[0];
    let path = link
        .strip_prefix("https://notes.example.org")
        .unwrap()
        .to_string();
    let app = router(Config {
        vaults: load_entries(&f.data).unwrap(),
        users: true,
        data_dir: Some(f.data.clone()),
        editable_vaults: true,
        ..Default::default()
    })
    .unwrap();
    let post = |uri: &str, body: serde_json::Value| {
        Request::builder()
            .method(Method::POST)
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap()
    };
    let status = |r: axum::response::Response| r.status();
    let login = json!({ "email": email, "password": "a new password" });
    assert_eq!(
        status(
            app.clone()
                .oneshot(post("/login", login.clone()))
                .await
                .unwrap()
        ),
        StatusCode::UNAUTHORIZED
    );
    let page = app
        .clone()
        .oneshot(Request::get(&path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::OK);
    let html = page.into_body().collect().await.unwrap().to_bytes();
    assert!(String::from_utf8_lossy(&html).contains("autocomplete=\"new-password\""));
    let short = post(&path, json!({ "password": "short" }));
    assert_eq!(
        status(app.clone().oneshot(short).await.unwrap()),
        StatusCode::BAD_REQUEST
    );
    let set = app
        .clone()
        .oneshot(post(&path, json!({ "password": "a new password" })))
        .await
        .unwrap();
    assert_eq!(set.status(), StatusCode::OK);
    assert!(set.headers().contains_key(header::SET_COOKIE));
    assert_eq!(
        status(app.clone().oneshot(post("/login", login)).await.unwrap()),
        StatusCode::OK
    );
    // Single use.
    let again = post(&path, json!({ "password": "another password" }));
    assert_eq!(
        status(app.clone().oneshot(again).await.unwrap()),
        StatusCode::GONE
    );
}
