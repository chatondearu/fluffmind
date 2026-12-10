//! Attachment upload and delete (ADR-026 § 1, 4, 6; card A1b, PRD-046 Q5) on an open instance:
//! names, symlinks, types, sizes, the CSRF rule, collisions, content roots, interrupted uploads.
//! Access in the other modes: `solo_lock.rs`, `team_mode.rs`; snapshots: `snapshot.rs`; the
//! GitHub tree cap: `github_vault.rs`.

use std::path::Path;
use std::time::Duration;

use axum::body::{Body, Bytes};
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use fluffmind_server::config::VaultEntry;
use fluffmind_server::server::{router, Config};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tokio_stream::wrappers::ReceiverStream;
use tower::ServiceExt;

const MIB: usize = 1024 * 1024;
const CAP: usize = 25 * MIB;
const PDF: &[u8] = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n";

fn png(len: usize) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.resize(len.max(8), 7);
    bytes
}

fn app_with(vault: &Path, roots: &[&str]) -> Router {
    router(Config {
        vaults: vec![VaultEntry {
            id: "default".into(),
            path: vault.to_path_buf(),
            content_roots: roots.iter().map(|r| r.to_string()).collect(),
            ..Default::default()
        }],
        ..Default::default()
    })
    .unwrap()
}

fn app(vault: &Path) -> Router {
    app_with(vault, &[])
}

async fn call(app: &Router, request: Request<Body>) -> (StatusCode, Value) {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn query(name: &str) -> String {
    let encoded: String = name
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect();
    format!("/api/attachments?name={encoded}")
}

fn upload_request(name: &str, content_type: Option<&str>, body: Body) -> Request<Body> {
    let mut builder = Request::post(query(name));
    if let Some(content_type) = content_type {
        builder = builder.header(header::CONTENT_TYPE, content_type);
    }
    builder.body(body).unwrap()
}

async fn upload(app: &Router, name: &str, bytes: &[u8]) -> (StatusCode, Value) {
    let request = upload_request(
        name,
        Some("application/octet-stream"),
        Body::from(bytes.to_vec()),
    );
    call(app, request).await
}

/// A body without `Content-Length`, sent in chunks of at most 1 MiB.
fn chunked(bytes: Vec<u8>) -> Body {
    let chunks: Vec<Result<Bytes, std::io::Error>> = bytes
        .chunks(MIB)
        .map(|c| Ok(Bytes::copy_from_slice(c)))
        .collect();
    Body::from_stream(tokio_stream::iter(chunks))
}

/// Every file under `dir`, vault-relative, sorted.
fn files(dir: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path.strip_prefix(root).unwrap();
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

fn no_temp(dir: &Path) {
    let left: Vec<String> = files(dir)
        .into_iter()
        .filter(|f| f.ends_with(".tmp"))
        .collect();
    assert!(left.is_empty(), "temp files left: {left:?}");
}

#[tokio::test]
async fn an_upload_lands_in_attachments_and_is_listed_and_served() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    let bytes = png(20_000);
    let (status, body) = upload(&app, "Screen Shot.png", &bytes).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(
        body,
        json!({ "path": "attachments/Screen-Shot.png", "name": "Screen-Shot.png", "size": 20_000, "type": "image/png" })
    );
    assert_eq!(
        std::fs::read(dir.path().join("attachments/Screen-Shot.png")).unwrap(),
        bytes
    );
    let (_, list) = call(
        &app,
        Request::get("/api/attachments")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(
        list["attachments"],
        json!([{ "path": "attachments/Screen-Shot.png", "size": 20_000 }])
    );
    let served = app
        .clone()
        .oneshot(
            Request::get("/api/attachments/attachments/Screen-Shot.png")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(served.status(), StatusCode::OK);
    assert_eq!(served.headers()[header::CONTENT_TYPE], "image/png");
    // A PDF and an SVG too; the type is the sniffed one.
    let (status, body) = upload(&app, "doc.PDF", PDF).await;
    assert_eq!(
        (status, body["type"].clone()),
        (StatusCode::CREATED, json!("application/pdf"))
    );
    assert_eq!(body["path"], "attachments/doc.pdf");
    let (status, body) = upload(
        &app,
        "logo.svg",
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
    )
    .await;
    assert_eq!(
        (status, body["type"].clone()),
        (StatusCode::CREATED, json!("image/svg+xml"))
    );
}

#[tokio::test]
async fn names_are_sanitized_and_never_leave_attachments() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    for (name, saved) in [
        ("../x.png", "x.png"),
        ("a/b.png", "ab.png"),
        ("..\\y.png", "y.png"),
        ("%2e%2e%2fz.png", "2e2e2fz.png"),
        ("CON.png", "CON-file.png"),
        (".env.png", "env.png"),
        ("a\u{202e}b.png", "ab-1.png"),
        ("Contract (final).pdf", "Contract-final.pdf"),
    ] {
        let bytes = if saved.ends_with(".pdf") {
            PDF.to_vec()
        } else {
            png(64)
        };
        let (status, body) = upload(&app, name, &bytes).await;
        assert_eq!(status, StatusCode::CREATED, "{name}: {body}");
        assert_eq!(body["path"], format!("attachments/{saved}"), "{name}");
    }
    // A raw `%2e%2e%2f` in the query decodes to `../`: the same rule applies.
    let mut request = upload_request("x", Some("application/octet-stream"), Body::from(png(64)));
    *request.uri_mut() = "/api/attachments?name=%2e%2e%2fw.png".parse().unwrap();
    let (status, body) = call(&app, request).await;
    assert_eq!(
        (status, body["path"].clone()),
        (StatusCode::CREATED, json!("attachments/w.png"))
    );
    // Nothing was written outside `attachments/`, nor above the vault.
    assert!(files(dir.path())
        .iter()
        .all(|f| f.starts_with("attachments/")));
    assert!(!dir.path().parent().unwrap().join("x.png").exists());
}

#[tokio::test]
async fn names_types_and_empty_bodies_are_checked_before_saving() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    for (name, bytes, expected) in [
        (
            "photo.png",
            b"<html><script>alert(1)</script></html>".to_vec(),
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
        ),
        ("doc.png", PDF.to_vec(), StatusCode::UNSUPPORTED_MEDIA_TYPE),
        (
            "page.svg",
            b"<html><svg/></html>".to_vec(),
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
        ),
        ("tool.exe", png(64), StatusCode::UNSUPPORTED_MEDIA_TYPE),
        (
            "page.html",
            b"<html>".to_vec(),
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
        ),
        ("noext", png(64), StatusCode::UNSUPPORTED_MEDIA_TYPE),
        ("", png(64), StatusCode::BAD_REQUEST),
        ("empty.png", Vec::new(), StatusCode::BAD_REQUEST),
    ] {
        let (status, body) = upload(&app, name, &bytes).await;
        assert_eq!(status, expected, "{name}: {body}");
    }
    assert!(files(dir.path()).is_empty(), "{:?}", files(dir.path()));
}

#[tokio::test]
async fn the_size_cap_holds_with_and_without_a_content_length() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    // Announced over the cap: refused before reading (the body is never sent).
    let request = Request::post(query("big.png"))
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::CONTENT_LENGTH, "30000000")
        .body(Body::empty())
        .unwrap();
    assert_eq!(call(&app, request).await.0, StatusCode::PAYLOAD_TOO_LARGE);
    // Streamed one byte over: stopped, nothing kept.
    let over = upload_request(
        "big.png",
        Some("application/octet-stream"),
        chunked(png(CAP + 1)),
    );
    assert_eq!(call(&app, over).await.0, StatusCode::PAYLOAD_TOO_LARGE);
    assert!(!dir.path().join("attachments/big.png").exists());
    no_temp(dir.path());
    // Exactly the cap: saved (above the router's 16 MiB body limit).
    let (status, body) = upload(&app, "big.png", &png(CAP)).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["size"], CAP);
    let exact = upload_request(
        "chunked.png",
        Some("application/octet-stream"),
        chunked(png(CAP)),
    );
    assert_eq!(call(&app, exact).await.0, StatusCode::CREATED);
    no_temp(dir.path());
}

#[tokio::test]
async fn an_interrupted_upload_leaves_no_temp_file() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    // The body fails mid-stream (a connection reset).
    let chunks: Vec<Result<Bytes, std::io::Error>> = vec![
        Ok(Bytes::from(png(MIB))),
        Err(std::io::Error::other("connection reset")),
    ];
    let broken = upload_request(
        "cut.png",
        Some("application/octet-stream"),
        Body::from_stream(tokio_stream::iter(chunks)),
    );
    assert_eq!(call(&app, broken).await.0, StatusCode::BAD_REQUEST);
    no_temp(dir.path());

    // The client goes away while the server waits for more: the request is dropped.
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, std::io::Error>>(1);
    tx.send(Ok(Bytes::from(png(MIB)))).await.unwrap();
    let pending = upload_request(
        "gone.png",
        Some("application/octet-stream"),
        Body::from_stream(ReceiverStream::new(rx)),
    );
    let running = tokio::spawn(app.clone().oneshot(pending));
    let folder = dir.path().join("attachments");
    let mut waited = 0;
    while !folder.exists() || files(&folder).is_empty() {
        assert!(waited < 100, "the upload never started");
        tokio::time::sleep(Duration::from_millis(20)).await;
        waited += 1;
    }
    running.abort();
    let _ = running.await;
    drop(tx);
    no_temp(dir.path());
    assert!(files(&folder).is_empty());
}

#[tokio::test(start_paused = true)]
async fn an_upload_that_stalls_times_out() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Bytes, std::io::Error>>(1);
    tx.send(Ok(Bytes::from(png(64)))).await.unwrap();
    let stalled = upload_request(
        "slow.png",
        Some("application/octet-stream"),
        Body::from_stream(ReceiverStream::new(rx)),
    );
    let (status, _) = call(&app, stalled).await;
    assert_eq!(status, StatusCode::REQUEST_TIMEOUT);
    drop(tx);
    no_temp(dir.path());
}

#[tokio::test]
async fn only_raw_bytes_from_the_same_site_are_accepted() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    for content_type in [
        Some("multipart/form-data; boundary=x"),
        Some("text/plain"),
        Some("application/x-www-form-urlencoded"),
        Some("application/json"),
        None,
    ] {
        let request = upload_request("a.png", content_type, Body::from(png(64)));
        let (status, _) = call(&app, request).await;
        assert_eq!(
            status,
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "{content_type:?}"
        );
    }
    // `application/octet-stream` opens no other write route.
    for (method, uri) in [
        (Method::PUT, "/api/notes/x"),
        (Method::POST, "/api/notes"),
        (Method::POST, "/api/folders"),
        (Method::DELETE, "/api/attachments/attachments/a.png"),
        (Method::POST, "/api/attachments/a.png"),
        (Method::PUT, "/core/v1/vaults/default/notes/x"),
    ] {
        let request = Request::builder()
            .method(method.clone())
            .uri(uri)
            .header(header::CONTENT_TYPE, "application/octet-stream")
            .body(Body::from("{\"content\":\"x\"}"))
            .unwrap();
        assert_eq!(
            call(&app, request).await.0,
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "{method} {uri}"
        );
    }
    let mut cross = upload_request(
        "a.png",
        Some("application/octet-stream"),
        Body::from(png(64)),
    );
    cross
        .headers_mut()
        .insert("sec-fetch-site", "cross-site".parse().unwrap());
    assert_eq!(call(&app, cross).await.0, StatusCode::FORBIDDEN);
    assert!(files(dir.path()).is_empty(), "{:?}", files(dir.path()));
    // The app's own page sends `same-origin`.
    let mut same = upload_request(
        "a.png",
        Some("application/octet-stream"),
        Body::from(png(64)),
    );
    same.headers_mut()
        .insert("sec-fetch-site", "same-origin".parse().unwrap());
    assert_eq!(call(&app, same).await.0, StatusCode::CREATED);
}

#[tokio::test]
async fn a_taken_name_gets_a_number_and_is_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    std::fs::create_dir_all(dir.path().join("attachments")).unwrap();
    std::fs::write(dir.path().join("attachments/kept.png"), b"by hand").unwrap();
    let (_, first) = upload(&app, "photo.png", &png(64)).await;
    let (_, second) = upload(&app, "photo.png", &png(65)).await;
    let (_, third) = upload(&app, "kept.png", &png(66)).await;
    assert_eq!(first["path"], "attachments/photo.png");
    assert_eq!(second["path"], "attachments/photo-1.png");
    assert_eq!(third["path"], "attachments/kept-1.png");
    assert_eq!(
        std::fs::read(dir.path().join("attachments/kept.png")).unwrap(),
        b"by hand"
    );
    assert_eq!(
        std::fs::read(dir.path().join("attachments/photo.png"))
            .unwrap()
            .len(),
        64
    );

    // `full`, `full-1` … `full-999` taken: 409, nothing written.
    for n in 0..1000 {
        let name = if n == 0 {
            "full.png".to_string()
        } else {
            format!("full-{n}.png")
        };
        std::fs::write(dir.path().join("attachments").join(name), b"x").unwrap();
    }
    let (status, body) = upload(&app, "full.png", &png(64)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert_eq!(
        std::fs::read(dir.path().join("attachments/full.png")).unwrap(),
        b"x"
    );
    no_temp(dir.path());
}

#[tokio::test]
async fn with_content_roots_attachments_go_in_the_first_one() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("docs")).unwrap();
    let app = app_with(dir.path(), &["docs", "notes"]);
    let (status, body) = upload(&app, "diagram.png", &png(64)).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["path"], "docs/attachments/diagram.png");
    assert!(dir.path().join("docs/attachments/diagram.png").is_file());
    assert!(!dir.path().join("attachments").exists());
}

#[cfg(unix)]
#[tokio::test]
async fn a_symlinked_attachments_folder_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("attachments")).unwrap();
    let app = app(dir.path());
    let (status, body) = upload(&app, "x.png", &png(64)).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    assert!(
        files(outside.path()).is_empty(),
        "{:?}",
        files(outside.path())
    );

    // A symlinked content root above it too.
    let dir = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("docs")).unwrap();
    let app = app_with(dir.path(), &["docs"]);
    let (status, _) = upload(&app, "x.png", &png(64)).await;
    assert!(status.is_client_error(), "{status}");
    assert!(
        files(outside.path()).is_empty(),
        "{:?}",
        files(outside.path())
    );

    // A file named `attachments`.
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("attachments"), b"not a folder").unwrap();
    let (status, _) = upload(&app_with(dir.path(), &[]), "x.png", &png(64)).await;
    assert_eq!(status, StatusCode::CONFLICT);
}

/// An upload into `<folder>/attachments/` (ADR-029 § 1).
async fn upload_into(app: &Router, folder: &str, name: &str, bytes: &[u8]) -> (StatusCode, Value) {
    let folder: String = folder
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'/' => {
                (b as char).to_string()
            }
            b => format!("%{b:02X}"),
        })
        .collect();
    let request = Request::post(format!("{}&folder={folder}", query(name)))
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(Body::from(bytes.to_vec()))
        .unwrap();
    call(app, request).await
}

#[tokio::test]
async fn an_upload_with_a_folder_lands_in_its_attachments_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("projects/deep")).unwrap();
    let app = app(root);
    let (status, body) = upload_into(&app, "projects", "photo.png", &png(64)).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["path"], "projects/attachments/photo.png");
    assert!(root.join("projects/attachments/photo.png").is_file());
    // An existing `attachments/` is used as is.
    let (_, body) = upload_into(&app, "projects", "two.png", &png(64)).await;
    assert_eq!(body["path"], "projects/attachments/two.png");
    let (_, body) = upload_into(&app, "projects/deep", "photo.png", &png(64)).await;
    assert_eq!(body["path"], "projects/deep/attachments/photo.png");
    // Empty, or absent: the vault's attachments folder, as before.
    let (_, body) = upload_into(&app, "", "root.png", &png(64)).await;
    assert_eq!(body["path"], "attachments/root.png");
    let (_, body) = upload(&app, "compat.png", &png(64)).await;
    assert_eq!(body["path"], "attachments/compat.png");
    no_temp(root);

    // With content roots: empty is the first one's; a folder inside a root is taken.
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("docs/sub")).unwrap();
    let app = app_with(dir.path(), &["docs"]);
    let (_, body) = upload_into(&app, "", "a.png", &png(64)).await;
    assert_eq!(body["path"], "docs/attachments/a.png");
    let (_, body) = upload_into(&app, "docs/sub", "a.png", &png(64)).await;
    assert_eq!(body["path"], "docs/sub/attachments/a.png");
}

#[tokio::test]
async fn a_folder_upload_is_refused_outside_what_the_app_writes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("other")).unwrap();
    std::fs::create_dir_all(root.join("docs")).unwrap();
    let app = app_with(root, &["docs"]);
    let (status, body) = upload_into(&app, ".git", "x.png", &png(64)).await;
    assert_eq!(
        (status, body["reason"].clone()),
        (StatusCode::BAD_REQUEST, json!("hidden")),
        "{body}"
    );
    let (status, body) = upload_into(&app, "docs/.hidden", "x.png", &png(64)).await;
    assert_eq!(body["reason"], "hidden", "{status} {body}");
    for refused in ["../x", "/docs", "docs/../other", "docs//x"] {
        let (status, body) = upload_into(&app, refused, "x.png", &png(64)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}: {body}");
    }
    // Outside the content roots: the refusal of a note write there.
    let (status, body) = upload_into(&app, "other", "x.png", &png(64)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(
        body["error"].as_str().unwrap().contains("content roots"),
        "{body}"
    );
    // A folder that does not exist: 404, nothing created.
    let (status, body) = upload_into(&app, "docs/missing", "x.png", &png(64)).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert!(!root.join("docs/missing").exists());
    let (status, _) = upload_into(&app, "docs/note.md", "x.png", &png(64)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(files(root), Vec::<String>::new());
}

#[cfg(unix)]
#[tokio::test]
async fn a_symlinked_folder_or_attachments_folder_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("projects")).unwrap();
    std::fs::create_dir_all(root.join("real")).unwrap();
    std::os::unix::fs::symlink(outside.path(), root.join("projects/attachments")).unwrap();
    std::os::unix::fs::symlink(outside.path(), root.join("linked")).unwrap();
    std::os::unix::fs::symlink(root.join("real"), root.join("inside")).unwrap();
    let app = app(root);
    for folder in ["projects", "linked", "inside"] {
        let (status, body) = upload_into(&app, folder, "x.png", &png(64)).await;
        assert_eq!(
            (status, body["reason"].clone()),
            (StatusCode::CONFLICT, json!("symlink")),
            "{folder}: {body}"
        );
    }
    assert!(files(outside.path()).is_empty());
    assert!(!root.join("real/attachments").exists());
}

async fn delete(app: &Router, path: &str) -> (StatusCode, Value) {
    let request = Request::delete(format!("/api/attachments/{path}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{}"))
        .unwrap();
    call(app, request).await
}

#[tokio::test]
async fn a_writer_deletes_an_attachment_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("assets")).unwrap();
    std::fs::write(root.join("assets/old.png"), png(64)).unwrap();
    std::fs::write(root.join("note.md"), "# Note\n").unwrap();
    std::fs::write(root.join(".hidden.png"), png(64)).unwrap();
    let app = app(root);
    let (_, uploaded) = upload(&app, "photo.png", &png(64)).await;
    let path = uploaded["path"].as_str().unwrap();

    assert_eq!(
        delete(&app, path).await,
        (StatusCode::OK, json!({ "path": path, "deleted": true }))
    );
    assert!(!root.join(path).exists());
    assert_eq!(delete(&app, path).await.0, StatusCode::NOT_FOUND);
    // Any attachment of the vault, not only uploads (Obsidian keeps them anywhere).
    assert_eq!(delete(&app, "assets/old.png").await.0, StatusCode::OK);
    for refused in ["note.md", ".hidden.png", "../x.png", "attachments", "x.exe"] {
        let (status, _) = delete(&app, refused).await;
        assert!(
            status == StatusCode::NOT_FOUND || status == StatusCode::BAD_REQUEST,
            "{refused}: {status}"
        );
    }
    assert!(root.join("note.md").exists() && root.join(".hidden.png").exists());
    let (_, list) = call(
        &app,
        Request::get("/api/attachments")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(list["attachments"], json!([]));
}

#[cfg(unix)]
#[tokio::test]
async fn a_symlinked_attachment_is_never_deleted_nor_its_target() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("t.png"), png(64)).unwrap();
    std::os::unix::fs::symlink(outside.path().join("t.png"), dir.path().join("link.png")).unwrap();
    std::fs::create_dir_all(outside.path().join("d")).unwrap();
    std::fs::write(outside.path().join("d/in.png"), png(64)).unwrap();
    std::os::unix::fs::symlink(outside.path().join("d"), dir.path().join("dir")).unwrap();
    let app = app(dir.path());
    assert_eq!(delete(&app, "link.png").await.0, StatusCode::NOT_FOUND);
    assert_eq!(delete(&app, "dir/in.png").await.0, StatusCode::NOT_FOUND);
    assert!(outside.path().join("t.png").exists() && outside.path().join("d/in.png").exists());
    assert!(dir.path().join("link.png").symlink_metadata().is_ok());
}

#[tokio::test]
async fn renaming_or_deleting_a_note_leaves_its_attachments() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    let (_, uploaded) = upload(&app, "photo.png", &png(64)).await;
    let path = uploaded["path"].as_str().unwrap().to_string();
    let save = Request::post("/api/notes")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({ "id": "plan", "content": format!("![]({path})\n") }).to_string(),
        ))
        .unwrap();
    assert!(call(&app, save).await.0.is_success());
    let rename = Request::patch("/api/notes/plan")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({ "newId": "projects/plan" }).to_string()))
        .unwrap();
    assert!(call(&app, rename).await.0.is_success());
    assert!(dir.path().join(&path).is_file());
    let remove = Request::delete("/api/notes/projects/plan")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{}"))
        .unwrap();
    assert!(call(&app, remove).await.0.is_success());
    assert!(dir.path().join(&path).is_file());
}

/// Card A2: the SPA's event stream names an upload or a delete as `attachment` (with its
/// path), so the editor refreshes its file list; a note write stays `note-write`.
#[tokio::test]
async fn uploads_and_deletes_send_an_attachment_event() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());
    let response = app
        .clone()
        .oneshot(Request::get("/api/events").body(Body::empty()).unwrap())
        .await
        .unwrap();
    let mut stream = response.into_body();
    let (_, uploaded) = upload(&app, "photo.png", &png(64)).await;
    assert_eq!(
        delete(&app, "attachments/photo.png").await.0,
        StatusCode::OK
    );
    assert_eq!(uploaded["path"], "attachments/photo.png");

    let mut events = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_millis(500);
    while events.len() < 2 {
        let Ok(Some(Ok(frame))) = tokio::time::timeout_at(deadline, stream.frame()).await else {
            break;
        };
        let Ok(bytes) = frame.into_data() else {
            continue;
        };
        for line in String::from_utf8_lossy(&bytes).lines() {
            if let Some(data) = line.strip_prefix("data:") {
                events.push(serde_json::from_str::<Value>(data.trim()).unwrap());
            }
        }
    }
    let event = json!({ "type": "vault-invalidate", "workspaceId": "default", "reason": "attachment", "path": "attachments/photo.png" });
    assert_eq!(events, [event.clone(), event]);
}
