//! HTTP contract of the vault file API (PLAN-043 R1) over a temp vault.

use std::path::Path;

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
    router(Config {
        vaults: vec![VaultEntry {
            id: "default".into(),
            path: vault.to_path_buf(),
        }],
        token: token.map(Into::into),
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
    assert_eq!(body, json!({ "id": "a/b", "content": "# B2\n" }));

    let (status, body) = send(
        &app,
        Method::PATCH,
        &format!("{NOTES}/a/b"),
        None,
        Some(json!({ "newId": "c/d" })),
    )
    .await;
    assert_eq!((status, body), (StatusCode::OK, json!({ "id": "c/d" })));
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
        (StatusCode::OK, json!({ "path": "archive/projects" }))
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
    assert_eq!((status, body), (StatusCode::OK, json!({ "ok": true })));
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
    let response = open
        .clone()
        .oneshot(request("127.0.0.1:8788"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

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

#[test]
fn a_missing_vault_folder_fails_startup() {
    let dir = tempfile::tempdir().unwrap();
    let result = router(Config {
        vaults: vec![VaultEntry {
            id: "x".into(),
            path: dir.path().join("missing"),
        }],
        token: None,
    });
    assert!(result.is_err());
}
