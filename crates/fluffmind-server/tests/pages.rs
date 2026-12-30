//! Vault HTML pages (ADR-033, PLAN-051 § 1): what is indexed, the exact headers, the size cap
//! and containment.

use std::path::Path;

use axum::body::Body;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::Router;
use fluffmind_server::config::VaultEntry;
use fluffmind_server::server::{router, Config};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

/// ADR-033's header, copied from the ADR on purpose.
const CSP: &str = "sandbox allow-scripts allow-forms allow-downloads; default-src 'none'; \
script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; connect-src https:; \
form-action 'none'; base-uri 'none'; object-src 'none'; worker-src 'none'; frame-ancestors 'self'";

const PAGE: &str = "<!doctype html><script>document.title = 'x'</script>";
const MAX: u64 = 25 * 1024 * 1024;

fn write(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn app(vault: &Path) -> Router {
    router(Config {
        vaults: vec![VaultEntry {
            id: "default".into(),
            path: vault.to_path_buf(),
            ..Default::default()
        }],
        ..Default::default()
    })
    .unwrap()
}

async fn send(app: &Router, method: Method, uri: &str) -> (StatusCode, HeaderMap, Vec<u8>) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, headers, body.to_vec())
}

#[tokio::test]
async fn pages_are_their_own_kind() {
    let vault = tempfile::tempdir().unwrap();
    for rel in ["a.html", "dir/B.HTM", ".hidden.html", ".git/c.html"] {
        write(vault.path(), rel, PAGE);
    }
    write(vault.path(), "note.md", "# Note\n");
    let app = app(vault.path());

    let (status, _, body) = send(&app, Method::GET, "/api/pages").await;
    assert_eq!(status, StatusCode::OK);
    let size = PAGE.len();
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        json!({ "pages": [{ "path": "a.html", "size": size }, { "path": "dir/B.HTM", "size": size }], "truncated": false })
    );
    // Neither a note nor an attachment.
    let (_, _, notes) = send(&app, Method::GET, "/api/notes").await;
    assert!(!String::from_utf8(notes).unwrap().contains("a.html"));
    let (_, _, files) = send(&app, Method::GET, "/api/attachments").await;
    assert!(!String::from_utf8(files).unwrap().contains("a.html"));
    let (status, _, _) = send(&app, Method::GET, "/api/attachments/a.html").await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // A file written after the first scan is picked up.
    write(vault.path(), "late.html", PAGE);
    let mut found = false;
    for _ in 0..100 {
        let (status, _, _) = send(&app, Method::GET, "/api/pages/late.html").await;
        found = status == StatusCode::OK;
        if found {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(found);
}

#[tokio::test]
async fn a_page_is_served_with_the_sandbox_headers() {
    let vault = tempfile::tempdir().unwrap();
    write(vault.path(), "a.html", PAGE);
    let app = app(vault.path());
    for method in [Method::GET, Method::HEAD] {
        let head = method == Method::HEAD;
        let (status, headers, body) = send(&app, method, "/api/pages/a.html").await;
        assert_eq!(status, StatusCode::OK);
        for (name, value) in [
            ("content-type", "text/html; charset=utf-8"),
            ("content-security-policy", CSP),
            ("x-content-type-options", "nosniff"),
            ("referrer-policy", "no-referrer"),
            ("cross-origin-resource-policy", "same-origin"),
            ("cross-origin-embedder-policy", "credentialless"),
            ("cache-control", "private, no-cache"),
        ] {
            let got: Vec<_> = headers.get_all(name).iter().collect();
            assert_eq!(got, [value], "{name}");
        }
        assert!(!CSP.contains("allow-same-origin"));
        assert_eq!(headers[header::CONTENT_LENGTH], PAGE.len().to_string());
        assert_eq!(
            body,
            if head {
                b"".as_slice()
            } else {
                PAGE.as_bytes()
            }
        );
    }
}

/// Firefox frames a sandboxed page only with `cross-origin` (card android-12): the app's frame
/// and a link inside a page get it, every other request keeps `same-origin`.
#[tokio::test]
async fn only_a_frame_of_the_app_or_of_a_page_gets_a_cross_origin_page() {
    let vault = tempfile::tempdir().unwrap();
    write(vault.path(), "a.html", PAGE);
    let app = app(vault.path());
    for (dest, site, policy) in [
        (Some("iframe"), Some("same-origin"), "cross-origin"),
        (Some("iframe"), Some("same-site"), "same-origin"),
        (Some("iframe"), Some("cross-site"), "cross-origin"),
        (Some("document"), Some("cross-site"), "same-origin"),
        (Some("iframe"), Some("none"), "same-origin"),
        (Some("document"), Some("same-origin"), "same-origin"),
        (Some("empty"), Some("same-origin"), "same-origin"),
        (Some("iframe"), None, "same-origin"),
        (None, Some("same-origin"), "same-origin"),
    ] {
        let mut request = Request::builder().uri("/api/pages/a.html");
        for (name, value) in [("sec-fetch-dest", dest), ("sec-fetch-site", site)] {
            if let Some(value) = value {
                request = request.header(name, value);
            }
        }
        let response = app
            .clone()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let got: Vec<_> = response
            .headers()
            .get_all("cross-origin-resource-policy")
            .iter()
            .collect();
        assert_eq!(got, [policy], "{dest:?} {site:?}");
    }
}

#[tokio::test]
async fn a_page_over_the_cap_is_413_with_nothing_of_it() {
    let vault = tempfile::tempdir().unwrap();
    for (name, size) in [("at.html", MAX), ("over.html", MAX + 1)] {
        std::fs::File::create(vault.path().join(name))
            .unwrap()
            .set_len(size)
            .unwrap();
    }
    let app = app(vault.path());
    let (status, _, body) = send(&app, Method::GET, "/api/pages/at.html").await;
    assert_eq!((status, body.len() as u64), (StatusCode::OK, MAX));
    let (status, headers, body) = send(&app, Method::GET, "/api/pages/over.html").await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(headers[header::CONTENT_TYPE], "application/json");
    assert!(body.len() < 200);
}

#[cfg(unix)]
#[tokio::test]
async fn a_symlink_or_a_dot_segment_is_not_served() {
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "secret.html", PAGE);
    let vault = tempfile::tempdir().unwrap();
    write(vault.path(), ".hidden/a.html", PAGE);
    std::os::unix::fs::symlink(
        outside.path().join("secret.html"),
        vault.path().join("link.html"),
    )
    .unwrap();
    std::os::unix::fs::symlink(outside.path(), vault.path().join("dir")).unwrap();
    let app = app(vault.path());
    for uri in [
        "/api/pages/link.html",
        "/api/pages/dir/secret.html",
        "/api/pages/.hidden/a.html",
        "/api/pages/..%2Fsecret.html",
    ] {
        let (status, _, body) = send(&app, Method::GET, uri).await;
        assert!(status.is_client_error(), "{uri}: {status}");
        assert_ne!(body, PAGE.as_bytes(), "{uri}");
    }
}

async fn put(app: &Router, uri: &str, text: &str, hash: &str) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(Method::PUT)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({ "text": text, "expectedContentHash": hash }).to_string(),
        ))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

/// The `ETag` of a page, unquoted: what a save names.
async fn etag(app: &Router, uri: &str) -> String {
    let (status, headers, _) = send(app, Method::GET, uri).await;
    assert_eq!(status, StatusCode::OK, "{uri}");
    headers[header::ETAG]
        .to_str()
        .unwrap()
        .trim_matches('"')
        .to_string()
}

#[tokio::test]
async fn a_save_round_trips_the_bytes() {
    let vault = tempfile::tempdir().unwrap();
    let cases = [
        ("lf.html", "a\nb\n", "a\nc\n", "a\nc\n"),
        ("crlf.html", "a\r\nb\r\n", "a\r\nc\r\n", "a\r\nc\r\n"),
        ("bom.html", "\u{feff}a\n", "c\n", "\u{feff}c\n"),
        ("nobom.html", "a\n", "\u{feff}c\n", "c\n"),
    ];
    for (name, stored, _, _) in cases {
        write(vault.path(), name, stored);
    }
    let app = app(vault.path());
    for (name, _, typed, expected) in cases {
        let uri = format!("/api/pages/{name}");
        let hash = etag(&app, &uri).await;
        let (status, body) = put(&app, &uri, typed, &hash).await;
        assert_eq!(status, StatusCode::OK, "{name}: {body}");
        assert_eq!(
            std::fs::read(vault.path().join(name)).unwrap(),
            expected.as_bytes(),
            "{name}"
        );
        assert_eq!(body["contentHash"], etag(&app, &uri).await, "{name}");
    }
}

#[tokio::test]
async fn a_save_over_other_content_or_a_missing_page_writes_nothing() {
    let vault = tempfile::tempdir().unwrap();
    write(vault.path(), "a.html", "one");
    let app = app(vault.path());
    let hash = etag(&app, "/api/pages/a.html").await;
    write(vault.path(), "a.html", "elsewhere");
    let (status, body) = put(&app, "/api/pages/a.html", "two", &hash).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["reason"], "conflict");
    assert_ne!(body["contentHash"], hash);
    let read = std::fs::read_to_string(vault.path().join("a.html")).unwrap();
    assert_eq!(read, "elsewhere");

    // Never creates.
    std::fs::remove_file(vault.path().join("a.html")).unwrap();
    for uri in ["/api/pages/a.html", "/api/pages/new.html"] {
        let (status, body) = put(&app, uri, "two", &hash).await;
        assert_eq!(status, StatusCode::CONFLICT, "{uri}");
        assert_eq!(body["reason"], "gone", "{uri}");
    }
    assert!(!vault.path().join("a.html").exists());
    assert!(!vault.path().join("new.html").exists());
}

#[tokio::test]
async fn a_save_over_the_cap_writes_nothing() {
    let vault = tempfile::tempdir().unwrap();
    write(vault.path(), "a.html", "one");
    let app = app(vault.path());
    let hash = etag(&app, "/api/pages/a.html").await;
    // Over the text cap, then over the JSON body bound.
    for size in [MAX as usize + 1, 52 * 1024 * 1024] {
        let (status, _) = put(&app, "/api/pages/a.html", &"x".repeat(size), &hash).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{size}");
        let read = std::fs::read_to_string(vault.path().join("a.html")).unwrap();
        assert_eq!(read, "one");
    }
    // At the cap, past the router's 16 MiB body limit.
    let text = "x".repeat(MAX as usize);
    let (status, body) = put(&app, "/api/pages/a.html", &text, &hash).await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[cfg(unix)]
#[tokio::test]
async fn a_save_never_leaves_the_vault_or_the_page_kind() {
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "secret.html", "one");
    let vault = tempfile::tempdir().unwrap();
    write(vault.path(), ".hidden/a.html", "one");
    write(vault.path(), "note.md", "one");
    write(vault.path(), "real.html", "one");
    std::os::unix::fs::symlink(
        outside.path().join("secret.html"),
        vault.path().join("link.html"),
    )
    .unwrap();
    std::os::unix::fs::symlink(outside.path(), vault.path().join("dir")).unwrap();
    let app = app(vault.path());
    // Every file holds "one": the right hash, so only containment refuses.
    let hash = etag(&app, "/api/pages/real.html").await;
    for uri in [
        "/api/pages/link.html",
        "/api/pages/dir/secret.html",
        "/api/pages/.hidden/a.html",
        "/api/pages/..%2Fsecret.html",
        "/api/pages/note.md",
    ] {
        let (status, body) = put(&app, uri, "changed", &hash).await;
        assert!(status.is_client_error(), "{uri}: {status} {body}");
    }
    for path in [
        outside.path().join("secret.html"),
        vault.path().join(".hidden/a.html"),
        vault.path().join("note.md"),
    ] {
        assert_eq!(std::fs::read_to_string(path).unwrap(), "one");
    }
}

#[tokio::test]
async fn a_save_stays_inside_the_content_roots() {
    let vault = tempfile::tempdir().unwrap();
    write(vault.path(), "docs/in.html", "one");
    write(vault.path(), "out.html", "one");
    let app = router(Config {
        vaults: vec![VaultEntry {
            id: "default".into(),
            path: vault.path().to_path_buf(),
            content_roots: vec!["docs".into()],
            ..Default::default()
        }],
        ..Default::default()
    })
    .unwrap();
    let hash = etag(&app, "/api/pages/docs/in.html").await;
    let (status, _) = put(&app, "/api/pages/out.html", "two", &hash).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = put(&app, "/api/pages/docs/in.html", "two", &hash).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn a_save_is_a_page_event() {
    let vault = tempfile::tempdir().unwrap();
    write(vault.path(), "a.html", "one");
    let app = app(vault.path());
    let hash = etag(&app, "/api/pages/a.html").await;
    let events = Request::builder()
        .uri("/api/events")
        .body(Body::empty())
        .unwrap();
    let mut events = app.clone().oneshot(events).await.unwrap().into_body();
    let (status, _) = put(&app, "/api/pages/a.html", "two", &hash).await;
    assert_eq!(status, StatusCode::OK);
    let frame = tokio::time::timeout(std::time::Duration::from_secs(5), events.frame())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let text = String::from_utf8_lossy(frame.data_ref().unwrap()).to_string();
    let data: Value = serde_json::from_str(text.strip_prefix("data:").unwrap().trim()).unwrap();
    assert_eq!(data["reason"], "page");
    assert_eq!(data["path"], "a.html");
}
