//! The template routes (PRD-049 § 9 D12): `GET /api/vaults/{vault}/templates/files[/…]`. Who
//! may call them is in `solo_lock.rs` and `team_mode.rs`, their relay in `remote_proxy.rs`.

use std::path::Path;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use axum::Router;
use fluffmind_server::config::VaultEntry;
use fluffmind_server::server::{router, Config};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

fn app(vault: &Path, roots: &[&str], templates: Option<&str>) -> Router {
    router(Config {
        vaults: vec![VaultEntry {
            id: "notes".into(),
            path: vault.to_path_buf(),
            content_roots: roots.iter().map(|r| r.to_string()).collect(),
            templates: templates.map(str::to_string),
            ..Default::default()
        }],
        ..Default::default()
    })
    .unwrap()
}

fn write(root: &Path, path: &str, text: &[u8]) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

async fn get(app: &Router, rest: &str) -> (StatusCode, Value) {
    let uri = format!("/api/vaults/notes/templates/files{rest}");
    let request = Request::builder().uri(uri).body(Body::empty()).unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// A template the index refuses (`date: {{date}}` is no YAML) is listed and read as written.
const MEETING: &str = "---\ndate: {{date}}\n---\n# {{title}}\n";

#[tokio::test]
async fn templates_are_listed_and_read_as_written() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "templates/meeting.md", MEETING.as_bytes());
    write(root, "templates/sub/My idea.md", b"x");
    write(root, "templates/logo.png", b"not a note");
    write(root, "templates/.hidden.md", b"x");
    write(root, "templates/.git/a.md", b"x");
    write(root, "note.md", b"# Note\n");
    let app = app(root, &[], None);

    let (status, body) = get(&app, "").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        json!({ "templates": [
            { "path": "templates/meeting.md", "size": MEETING.len() },
            { "path": "templates/sub/My idea.md", "size": 1 },
        ] })
    );
    let (status, body) = get(&app, "/templates/meeting.md").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        json!({ "path": "templates/meeting.md", "text": MEETING })
    );
    let (status, body) = get(&app, "/templates/sub/My%20idea.md").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["text"], "x");
}

#[cfg(unix)]
#[tokio::test]
async fn nothing_outside_the_templates_folder_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("vault");
    write(&root, "templates/a.md", b"a");
    write(&root, "templates/.hidden.md", b"secret");
    write(&root, "templates/logo.png", b"secret");
    write(&root, "secret.md", b"secret");
    write(dir.path(), "outside.md", b"secret");
    write(dir.path(), "elsewhere/b.md", b"secret");
    std::os::unix::fs::symlink(root.join("secret.md"), root.join("templates/link.md")).unwrap();
    std::os::unix::fs::symlink(dir.path().join("elsewhere"), root.join("templates/linked"))
        .unwrap();
    let app = app(&root, &[], None);

    let (_, body) = get(&app, "").await;
    assert_eq!(
        body,
        json!({ "templates": [{ "path": "templates/a.md", "size": 1 }] })
    );
    for path in [
        "secret.md",
        "templates/link.md",
        "templates/linked/b.md",
        "templates/../secret.md",
        "templates/%2e%2e/secret.md",
        "templates/%2e%2e/%2e%2e/outside.md",
        "templates/.hidden.md",
        "templates/logo.png",
        "templates/missing.md",
    ] {
        let (status, body) = get(&app, &format!("/{path}")).await;
        assert!(status.is_client_error(), "{path}: {status} {body}");
        assert!(!body.to_string().contains("secret\""), "{path}: {body}");
        assert_eq!(body.get("text"), None, "{path}");
    }
}

#[cfg(unix)]
#[tokio::test]
async fn a_symlinked_or_missing_templates_folder_is_empty() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("vault");
    write(&root, "note.md", b"x");
    write(dir.path(), "elsewhere/b.md", b"secret");
    let empty = json!({ "templates": [] });
    assert_eq!(get(&app(&root, &[], None), "").await.1, empty);

    std::os::unix::fs::symlink(dir.path().join("elsewhere"), root.join("templates")).unwrap();
    let app = app(&root, &[], None);
    assert_eq!(get(&app, "").await.1, empty);
    let (status, _) = get(&app, "/templates/b.md").await;
    assert!(status.is_client_error(), "{status}");
}

/// An unreadable subfolder is skipped, never a 500 for the whole list.
#[cfg(unix)]
#[tokio::test]
async fn an_unreadable_subfolder_is_skipped() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "templates/a.md", b"a");
    write(root, "templates/locked/b.md", b"b");
    let locked = root.join("templates/locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let (status, body) = get(&app(root, &[], None), "").await;
    // Restore first so the temp dir can be removed whatever the assertions say.
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["templates"][0]["path"], "templates/a.md", "{body}");
}

#[tokio::test]
async fn the_folder_follows_the_vault_entry() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "foam/templates/a.md", b"a");
    write(root, "foam/tpl/b.md", b"b");
    write(root, "templates/outside-the-roots.md", b"x");

    // `<first content root>/templates`, then the entry's own.
    let (_, body) = get(&app(root, &["foam"], None), "").await;
    assert_eq!(
        body["templates"][0]["path"], "foam/templates/a.md",
        "{body}"
    );
    assert_eq!(body["templates"].as_array().unwrap().len(), 1);
    let app = app(root, &["foam"], Some("foam/tpl"));
    let (_, body) = get(&app, "").await;
    assert_eq!(body["templates"][0]["path"], "foam/tpl/b.md", "{body}");
    let (status, _) = get(&app, "/foam/templates/a.md").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_template_over_one_mebibyte_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "templates/big.md", &vec![b'a'; 1024 * 1024 + 1]);
    write(dir.path(), "templates/max.md", &vec![b'a'; 1024 * 1024]);
    let app = app(dir.path(), &[], None);
    let (status, body) = get(&app, "/templates/big.md").await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{body}");
    assert_eq!(body["reason"], "too-large");
    assert_eq!(get(&app, "/templates/max.md").await.0, StatusCode::OK);
}
