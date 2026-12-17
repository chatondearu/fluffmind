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
