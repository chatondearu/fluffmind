//! HTTP contract of the vault file API (PLAN-043 R1) over a temp vault.

use std::path::Path;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use fluffmind_server::config::VaultEntry;
use fluffmind_server::server::{router, Config};
use fluffmind_server::vault::FOLDER_MARKER;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

fn app(vault: &Path, token: Option<&str>) -> Router {
    app_with_roots(vault, token, &[])
}

fn app_with_roots(vault: &Path, token: Option<&str>, roots: &[&str]) -> Router {
    router(Config {
        vaults: vec![VaultEntry {
            id: "default".into(),
            path: vault.to_path_buf(),
            content_roots: roots.iter().map(|r| r.to_string()).collect(),
            ..Default::default()
        }],
        token: token.map(Into::into),
        snapshot_idle: Duration::from_secs(120),
        ..Default::default()
    })
    .unwrap()
}

async fn send(
    app: &Router,
    method: Method,
    uri: &str,
    bearer: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method.clone()).uri(uri);
    if method != Method::GET {
        request = request.header(header::CONTENT_TYPE, "application/json");
    }
    if let Some(token) = bearer {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
    let response = app
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

const NOTES: &str = "/core/v1/vaults/default/notes";
const FOLDERS: &str = "/core/v1/vaults/default/folders";

#[tokio::test]
async fn note_write_read_rename_delete_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), None);

    let (status, body) = send(
        &app,
        Method::PUT,
        &format!("{NOTES}/a/b"),
        None,
        Some(json!({ "content": "# B\n" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(body["created"], true);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a/b.md")).unwrap(),
        "# B\n"
    );

    let (status, body) = send(
        &app,
        Method::PUT,
        &format!("{NOTES}/a/b"),
        None,
        Some(json!({ "content": "# B2\n" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["created"], false);

    let (status, body) = send(&app, Method::GET, &format!("{NOTES}/a/b"), None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({
            "note": { "id": "a/b", "title": "B2", "frontmatter": {}, "content": "# B2\n" },
            "links": [],
            "backlinks": []
        })
    );

    let (status, body) = send(
        &app,
        Method::PATCH,
        &format!("{NOTES}/a/b"),
        None,
        Some(json!({ "newId": "c/d" })),
    )
    .await;
    let links = json!({ "notes": 0, "links": 0, "skipped": [] });
    assert_eq!(
        (status, body),
        (StatusCode::OK, json!({ "id": "c/d", "links": links }))
    );
    assert!(!dir.path().join("a/b.md").exists());
    assert_eq!(
        std::fs::read_to_string(dir.path().join("c/d.md")).unwrap(),
        "# B2\n"
    );

    let (status, body) = send(&app, Method::DELETE, &format!("{NOTES}/c/d"), None, None).await;
    assert_eq!(
        (status, body["deleted"].clone()),
        (StatusCode::OK, json!(true))
    );
    let (status, _) = send(&app, Method::GET, &format!("{NOTES}/c/d"), None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, body) = send(&app, Method::DELETE, &format!("{NOTES}/c/d"), None, None).await;
    assert_eq!(body["deleted"], false);

    // No temp file left behind, and the save path never touched Git.
    let names: Vec<_> = std::fs::read_dir(dir.path().join("c")).unwrap().collect();
    assert!(names.is_empty());
    assert!(!dir.path().join(".git").exists());
}

#[tokio::test]
async fn rename_refuses_an_existing_target_and_a_missing_source() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), None);
    for id in ["x", "y"] {
        send(
            &app,
            Method::PUT,
            &format!("{NOTES}/{id}"),
            None,
            Some(json!({ "content": id })),
        )
        .await;
    }
    let (status, _) = send(
        &app,
        Method::PATCH,
        &format!("{NOTES}/x"),
        None,
        Some(json!({ "newId": "y" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = send(
        &app,
        Method::PATCH,
        &format!("{NOTES}/nope"),
        None,
        Some(json!({ "newId": "z" })),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("y.md")).unwrap(),
        "y"
    );
}

#[tokio::test]
async fn concurrent_writes_to_one_note_serialize() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), None);
    let writes = (0..16).map(|i| {
        let app = app.clone();
        tokio::spawn(async move {
            let content = format!("version {i}\n").repeat(1000);
            send(
                &app,
                Method::PUT,
                &format!("{NOTES}/race"),
                None,
                Some(json!({ "content": content })),
            )
            .await
        })
    });
    let mut created = 0;
    for write in writes.collect::<Vec<_>>() {
        let (status, body) = write.await.unwrap();
        assert!(status.is_success());
        created += usize::from(body["created"] == true);
    }
    // Under the vault mutex exactly one writer sees the note missing.
    assert_eq!(created, 1);
    let content = std::fs::read_to_string(dir.path().join("race.md")).unwrap();
    let first = content.lines().next().unwrap().to_string();
    assert_eq!(
        content,
        format!("{first}\n").repeat(1000),
        "one whole write wins"
    );
    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .filter(|n| n != "race.md")
        .collect();
    assert!(leftovers.is_empty(), "temp files left: {leftovers:?}");
}

#[tokio::test]
async fn path_traversal_is_rejected() {
    let parent = tempfile::tempdir().unwrap();
    let vault = parent.path().join("vault");
    std::fs::create_dir(&vault).unwrap();
    let app = app(&vault, None);
    let put = Some(json!({ "content": "pwned" }));

    for id in [
        "..%2Fescape",
        "a/..%2F..%2Fescape",
        "%2Fetc%2Fescape",
        "a%5C..%5Cescape",
        "a//b",
        "a/./b",
        "note.md",
    ] {
        let (status, _) = send(
            &app,
            Method::PUT,
            &format!("{NOTES}/{id}"),
            None,
            put.clone(),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "id {id}");
    }
    let (status, _) = send(
        &app,
        Method::PATCH,
        &format!("{NOTES}/x"),
        None,
        Some(json!({ "newId": "../escape" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = send(
        &app,
        Method::POST,
        FOLDERS,
        None,
        Some(json!({ "path": "../escape" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = send(
        &app,
        Method::DELETE,
        &format!("{FOLDERS}/..%2F..?recursive=1"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(!parent.path().join("escape.md").exists());
    assert!(!parent.path().join("escape").exists());
}

#[cfg(unix)]
#[tokio::test]
async fn symlinks_out_of_the_vault_are_rejected() {
    use std::os::unix::fs::symlink;

    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret.md"), "secret").unwrap();
    let dir = tempfile::tempdir().unwrap();
    symlink(outside.path(), dir.path().join("out")).unwrap();
    symlink(outside.path().join("secret.md"), dir.path().join("leak.md")).unwrap();
    let app = app(dir.path(), None);

    for (method, uri, body) in [
        (Method::GET, format!("{NOTES}/out/secret"), None),
        (Method::GET, format!("{NOTES}/leak"), None),
        (
            Method::PUT,
            format!("{NOTES}/out/new"),
            Some(json!({ "content": "x" })),
        ),
        (
            Method::PUT,
            format!("{NOTES}/leak"),
            Some(json!({ "content": "x" })),
        ),
        (Method::DELETE, format!("{NOTES}/out/secret"), None),
        (
            Method::POST,
            FOLDERS.to_string(),
            Some(json!({ "path": "out/sub" })),
        ),
        (Method::DELETE, format!("{FOLDERS}/out?recursive=1"), None),
    ] {
        let (status, body) = send(&app, method.clone(), &uri, None, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{method} {uri}");
        assert_eq!(body["error"], "Path escapes the vault root");
    }
    assert_eq!(
        std::fs::read_to_string(outside.path().join("secret.md")).unwrap(),
        "secret"
    );
    assert!(!outside.path().join("new.md").exists());
    assert!(!outside.path().join("sub").exists());
}

#[tokio::test]
async fn folders_create_rename_delete() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), None);

    let (status, _) = send(
        &app,
        Method::POST,
        FOLDERS,
        None,
        Some(json!({ "path": "projects/alpha" })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("projects/alpha").join(FOLDER_MARKER)).unwrap(),
        "{}\n"
    );

    let (status, body) = send(
        &app,
        Method::PATCH,
        &format!("{FOLDERS}/projects"),
        None,
        Some(json!({ "newPath": "archive/projects" })),
    )
    .await;
    assert_eq!(
        (status, body),
        (
            StatusCode::OK,
            json!({ "path": "archive/projects", "links": { "notes": 0, "links": 0, "skipped": [] } })
        )
    );
    assert!(dir
        .path()
        .join("archive/projects/alpha")
        .join(FOLDER_MARKER)
        .exists());

    let (status, _) = send(
        &app,
        Method::PATCH,
        &format!("{FOLDERS}/archive"),
        None,
        Some(json!({ "newPath": "archive/inner" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    send(
        &app,
        Method::PUT,
        &format!("{NOTES}/archive/projects/alpha/n"),
        None,
        Some(json!({ "content": "n" })),
    )
    .await;
    let (status, _) = send(
        &app,
        Method::DELETE,
        &format!("{FOLDERS}/archive/projects/alpha"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    send(
        &app,
        Method::DELETE,
        &format!("{NOTES}/archive/projects/alpha/n"),
        None,
        None,
    )
    .await;
    let (status, _) = send(
        &app,
        Method::DELETE,
        &format!("{FOLDERS}/archive/projects/alpha"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!dir.path().join("archive/projects/alpha").exists());

    send(
        &app,
        Method::PUT,
        &format!("{NOTES}/archive/deep/n"),
        None,
        Some(json!({ "content": "n" })),
    )
    .await;
    let (status, _) = send(
        &app,
        Method::DELETE,
        &format!("{FOLDERS}/archive?recursive=true"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!dir.path().join("archive").exists());
    let (status, _) = send(
        &app,
        Method::DELETE,
        &format!("{FOLDERS}/archive"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn guards_token_host_content_type_and_unknown_vault() {
    let dir = tempfile::tempdir().unwrap();
    let gated = app(dir.path(), Some("s3cret"));
    let uri = format!("{NOTES}/a");

    let (status, body) = send(&gated, Method::GET, "/health", None, None).await;
    assert_eq!(
        (status, body),
        (
            StatusCode::OK,
            json!({ "ok": true, "app": "fluffmind", "api": 2, "signIn": "none", "relink": true, "attachmentWrites": true, "history": true, "agentApi": 2 })
        )
    );
    let (status, _) = send(&gated, Method::GET, &uri, None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = send(&gated, Method::GET, &uri, Some("wrong!"), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = send(&gated, Method::GET, &uri, Some("s3cret"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send(
        &gated,
        Method::GET,
        "/core/v1/vaults/other/notes/a",
        Some("s3cret"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let open = app(dir.path(), None);
    let request = |host: &str| {
        Request::builder()
            .uri(format!("{NOTES}/a"))
            .header(header::HOST, host)
            .body(Body::empty())
            .unwrap()
    };
    let response = open.clone().oneshot(request("evil.example")).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    // The Host guard accepts what the bind check accepts: localhost, 127.0.0.0/8, ::1.
    for host in [
        "127.0.0.1:8788",
        "127.0.0.2",
        "LOCALHOST:1",
        "[::1]:8788",
        "[::1]",
    ] {
        let response = open.clone().oneshot(request(host)).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{host}");
    }
    for host in [
        "127.0.0.1.evil.example",
        "128.0.0.1",
        "[::2]:1",
        "localhost.evil:80",
    ] {
        let response = open.clone().oneshot(request(host)).await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{host}");
    }

    let text_plain = Request::builder()
        .method(Method::PUT)
        .uri(format!("{NOTES}/a"))
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::from("{\"content\":\"x\"}"))
        .unwrap();
    let response = open.clone().oneshot(text_plain).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert!(!dir.path().join("a.md").exists());

    let (status, body) = send(&open, Method::PUT, &uri, None, Some(json!({ "text": "x" }))).await;
    assert_eq!(
        (status, body["error"].clone()),
        (
            StatusCode::BAD_REQUEST,
            json!("Body must include string \"content\"")
        )
    );
}

#[tokio::test]
async fn a_body_over_16_mb_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), None);
    let content = "x".repeat(16 * 1024 * 1024);
    let (status, body) = send(
        &app,
        Method::PUT,
        &format!("{NOTES}/big"),
        None,
        Some(json!({ "content": content })),
    )
    .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert!(body["error"].is_string(), "{body}");
    assert!(!dir.path().join("big.md").exists());
}

#[test]
fn a_missing_vault_folder_fails_startup() {
    let dir = tempfile::tempdir().unwrap();
    let result = router(Config {
        vaults: vec![VaultEntry {
            id: "x".into(),
            path: dir.path().join("missing"),
            ..Default::default()
        }],
        ..Default::default()
    });
    assert!(result.is_err());
}

fn write(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

#[tokio::test]
async fn list_and_read_follow_the_node_index() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "b.md",
        "---\ntags: [x]\n---\n# Beta\nLinks [[a]], [[deep]], [[nope|Gone]].",
    );
    write(root, "z/a.md", "no heading");
    write(root, "z/deep.md", "# Alpha deep");
    write(root, "broken.md", "---\na: [\n---\n# Broken");
    write(root, ".git/x.md", "# ignored");
    write(root, "node_modules/y.md", "# ignored");
    write(root, "notes.txt", "not a note");
    write(root, "empty/.fluffmind-folder", "{}\n");
    write(root, "z/inner/.fluffmind-folder", "{}\n");
    let app = app(root, None);

    let (status, body) = send(&app, Method::GET, NOTES, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({
            "notes": [
                // No title, no first-line heading: the file name.
                { "id": "z/a", "title": "a", "frontmatter": {} },
                { "id": "z/deep", "title": "Alpha deep", "frontmatter": {} },
                { "id": "b", "title": "Beta", "frontmatter": { "tags": ["x"] } },
            ],
            "folders": ["empty", "z/inner"],
        })
    );

    let (status, body) = send(&app, Method::GET, &format!("{NOTES}/b"), None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["note"]["content"],
        "# Beta\nLinks [[a]], [[deep]], [[nope|Gone]]."
    );
    assert_eq!(
        body["links"],
        json!([
            { "target": "a", "resolvedId": "z/a" },
            { "target": "deep", "resolvedId": "z/deep" },
            { "target": "nope", "alias": "Gone", "resolvedId": null },
        ])
    );
    for missing in ["broken", ".git/x", "nothing"] {
        let (status, _) = send(&app, Method::GET, &format!("{NOTES}/{missing}"), None, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{missing}");
    }
}

#[tokio::test]
async fn content_roots_limit_list_and_read() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "foam/in.md", "# In");
    write(dir.path(), "foam-old/out.md", "# Out");
    write(dir.path(), "src/.fluffmind-folder", "{}\n");
    let app = app_with_roots(dir.path(), None, &["foam"]);

    let (_, body) = send(&app, Method::GET, NOTES, None, None).await;
    assert_eq!(
        body,
        json!({ "notes": [{ "id": "foam/in", "title": "In", "frontmatter": {} }], "folders": [] })
    );
    let (status, _) = send(
        &app,
        Method::GET,
        &format!("{NOTES}/foam-old/out"),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn core_writes_show_up_in_the_next_list() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), None);
    assert_eq!(
        send(&app, Method::GET, NOTES, None, None).await.1["notes"],
        json!([])
    );

    let put = Some(json!({ "content": "# New" }));
    send(&app, Method::PUT, &format!("{NOTES}/n"), None, put).await;
    send(
        &app,
        Method::POST,
        FOLDERS,
        None,
        Some(json!({ "path": "f" })),
    )
    .await;
    let (_, body) = send(&app, Method::GET, NOTES, None, None).await;
    assert_eq!(body["notes"][0]["title"], "New");
    assert_eq!(body["folders"], json!(["f"]));

    let rename = Some(json!({ "newId": "m" }));
    send(&app, Method::PATCH, &format!("{NOTES}/n"), None, rename).await;
    send(&app, Method::DELETE, &format!("{FOLDERS}/f"), None, None).await;
    let (_, body) = send(&app, Method::GET, NOTES, None, None).await;
    assert_eq!(
        body["notes"],
        json!([{ "id": "m", "title": "New", "frontmatter": {} }])
    );
    assert_eq!(body["folders"], json!([]));
}

/// PLAN-043 R2a: an external edit shows up in the next read within 1 s.
#[tokio::test]
async fn external_edits_show_up_within_one_second() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.md", "# Old");
    let app = app(dir.path(), None);
    assert_eq!(
        send(&app, Method::GET, NOTES, None, None).await.1["notes"][0]["title"],
        "Old"
    );
    // Let the platform watcher settle (FSEvents can replay the initial write).
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;

    write(dir.path(), "a.md", "# New title");
    write(dir.path(), "sub/b.md", "# Added");
    write(dir.path(), "sub/dir/.fluffmind-folder", "{}\n");
    let started = std::time::Instant::now();
    let expected = json!({
        "notes": [
            { "id": "sub/b", "title": "Added", "frontmatter": {} },
            { "id": "a", "title": "New title", "frontmatter": {} },
        ],
        "folders": ["sub/dir"],
    });
    loop {
        let (_, body) = send(&app, Method::GET, NOTES, None, None).await;
        if body == expected {
            break;
        }
        assert!(
            started.elapsed().as_millis() < 1000,
            "stale after 1 s: {body}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let (_, body) = send(&app, Method::GET, &format!("{NOTES}/a"), None, None).await;
    assert_eq!(body["note"]["title"], "New title");

    std::fs::remove_file(dir.path().join("a.md")).unwrap();
    let (status, _) = send(&app, Method::GET, &format!("{NOTES}/a"), None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

const GRAPH: &str = "/core/v1/vaults/default/graph";
const SEARCH: &str = "/core/v1/vaults/default/search";

/// PLAN-043 R2b: the rules of Node's `buildVaultIndex` backlinks, `getGraph` and
/// `searchNotes`.
#[tokio::test]
async fn backlinks_graph_and_search_follow_the_node_index() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    // `hub` is linked twice by `a`, once by short name from `x/b`, and links itself.
    write(root, "hub.md", "# Hub\n[[hub]] [[a]]");
    write(root, "a.md", "# Alpha\n[[hub]] and [[hub|again]] [[gone]]");
    write(root, "x/b.md", "---\ntags: [t]\n---\n# Beta\n[[x/hub]]");
    // Two notes named `dup`: a short link to it is dead.
    write(root, "p/dup.md", "# Dup one\n[[dup]]");
    write(root, "q/dup.md", "# Dup two");
    write(root, "broken.md", "---\na: [\n---\n[[hub]]");
    let app = app(root, None);

    let (status, body) = send(&app, Method::GET, &format!("{NOTES}/hub"), None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["backlinks"],
        json!([
            { "id": "a", "title": "Alpha", "frontmatter": {} },
            { "id": "a", "title": "Alpha", "frontmatter": {} },
            { "id": "x/b", "title": "Beta", "frontmatter": { "tags": ["t"] } },
        ])
    );
    let (_, body) = send(&app, Method::GET, &format!("{NOTES}/q/dup"), None, None).await;
    assert_eq!(body["backlinks"], json!([]));

    let (status, body) = send(&app, Method::GET, GRAPH, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["nodes"],
        json!([
            { "id": "a", "title": "Alpha" },
            { "id": "hub", "title": "Hub" },
            { "id": "p/dup", "title": "Dup one" },
            { "id": "q/dup", "title": "Dup two" },
            { "id": "x/b", "title": "Beta" },
        ])
    );
    assert_eq!(
        body["edges"],
        json!([
            { "source": "a", "target": "hub" },
            { "source": "a", "target": "hub" },
            { "source": "hub", "target": "hub" },
            { "source": "hub", "target": "a" },
            { "source": "x/b", "target": "hub" },
        ])
    );

    let search = |query: &str| format!("{SEARCH}?{query}");
    let (status, body) = send(&app, Method::GET, &search("q=DUP"), None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!([{ "id": "p/dup", "title": "Dup one" }, { "id": "q/dup", "title": "Dup two" }])
    );
    // Title or id, case-insensitive; tags are not searched (the UI filters the list).
    let (_, body) = send(&app, Method::GET, &search("q=%20x%2F"), None, None).await;
    assert_eq!(body, json!([{ "id": "x/b", "title": "Beta" }]));
    let (_, body) = send(&app, Method::GET, &search("q=t"), None, None).await;
    assert_eq!(
        body,
        json!([{ "id": "x/b", "title": "Beta" }, { "id": "q/dup", "title": "Dup two" }])
    );
    for (query, expected) in [
        ("q=u&limit=1", 1),
        ("q=u&limit=0", 1),
        ("q=u&limit=-3", 1),
        ("q=u&limit=x", 3),
    ] {
        let (_, body) = send(&app, Method::GET, &search(query), None, None).await;
        assert_eq!(body.as_array().unwrap().len(), expected, "{query}");
    }
    for query in ["q=%20%20", "", "q=zzz"] {
        assert_eq!(
            send(&app, Method::GET, &search(query), None, None).await.1,
            json!([])
        );
    }

    let (status, _) = send(&app, Method::GET, "/core/v1/vaults/nope/graph", None, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// Reads SSE `data:` lines from an open event stream until `count` arrived or `wait` ran out.
async fn next_events(body: &mut Body, count: usize, wait: std::time::Duration) -> Vec<Value> {
    let mut events = Vec::new();
    let deadline = tokio::time::Instant::now() + wait;
    while events.len() < count {
        let Ok(Some(Ok(frame))) = tokio::time::timeout_at(deadline, body.frame()).await else {
            break;
        };
        let Ok(bytes) = frame.into_data() else {
            continue;
        };
        for line in String::from_utf8_lossy(&bytes).lines() {
            if let Some(data) = line.strip_prefix("data:") {
                events.push(serde_json::from_str(data.trim()).unwrap());
            }
        }
    }
    events
}

/// PLAN-043 R2b: a save emits one SSE event within 100 ms.
#[tokio::test]
async fn a_save_emits_one_event_within_100_ms() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path(), Some("secret"));

    let request = |bearer: Option<&str>| {
        let mut request = Request::builder().uri("/core/v1/events");
        if let Some(token) = bearer {
            request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
        }
        request.body(Body::empty()).unwrap()
    };
    let denied = app.clone().oneshot(request(None)).await.unwrap();
    assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
    let response = app.clone().oneshot(request(Some("secret"))).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/event-stream"
    );
    let mut stream = response.into_body();
    let quiet = std::time::Duration::from_millis(200);

    let started = std::time::Instant::now();
    let put = Some(json!({ "content": "# Hello" }));
    let (status, _) = send(
        &app,
        Method::PUT,
        &format!("{NOTES}/a/b"),
        Some("secret"),
        put,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let events = next_events(&mut stream, 1, std::time::Duration::from_millis(100)).await;
    assert!(
        started.elapsed().as_millis() < 100,
        "{:?}",
        started.elapsed()
    );
    assert_eq!(
        events,
        [json!({ "vault": "default", "change": "created", "id": "a/b" })]
    );
    assert_eq!(
        next_events(&mut stream, 1, quiet).await,
        Vec::<Value>::new(),
        "one event per save"
    );

    let put = Some(json!({ "content": "# Again" }));
    send(
        &app,
        Method::PUT,
        &format!("{NOTES}/a/b"),
        Some("secret"),
        put,
    )
    .await;
    let rename = Some(json!({ "newId": "c" }));
    send(
        &app,
        Method::PATCH,
        &format!("{NOTES}/a/b"),
        Some("secret"),
        rename,
    )
    .await;
    send(
        &app,
        Method::DELETE,
        &format!("{NOTES}/c"),
        Some("secret"),
        None,
    )
    .await;
    // Deleting a missing note changes nothing: no event.
    send(
        &app,
        Method::DELETE,
        &format!("{NOTES}/c"),
        Some("secret"),
        None,
    )
    .await;
    send(
        &app,
        Method::POST,
        FOLDERS,
        Some("secret"),
        Some(json!({ "path": "f" })),
    )
    .await;
    // A refused write sends nothing.
    let bad = Some(json!({ "content": "x" }));
    send(
        &app,
        Method::PUT,
        &format!("{NOTES}/../x"),
        Some("secret"),
        bad,
    )
    .await;
    assert_eq!(
        next_events(&mut stream, 8, quiet).await,
        [
            json!({ "vault": "default", "change": "changed", "id": "a/b" }),
            json!({ "vault": "default", "change": "moved", "id": "a/b", "to": "c", "folder": false }),
            json!({ "vault": "default", "change": "deleted", "id": "a/b" }),
            json!({ "vault": "default", "change": "created", "id": "c" }),
            json!({ "vault": "default", "change": "deleted", "id": "c" }),
            json!({ "vault": "default", "change": "trash" }),
            json!({ "vault": "default", "change": "tree" }),
        ]
    );
}
