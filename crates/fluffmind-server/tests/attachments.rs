//! Vault attachments, read side (ADR-026 § 3, 5; card A1a): the list and the served files of
//! an open instance, with their guards (paths, hidden files, symlinks, types, headers) and the
//! watcher-maintained index. Access in the other modes: `solo_lock.rs`, `team_mode.rs`.

use std::path::Path;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, HeaderMap, Request, StatusCode};
use axum::Router;
use fluffmind_server::config::VaultEntry;
use fluffmind_server::server::{router, Config};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

/// A PNG bigger than the sniffed head, so the rest is streamed from the handle.
fn png() -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend((0..20_000u32).map(|i| (i % 251) as u8));
    bytes
}

const PDF: &[u8] = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n1 0 obj\n<<>>\nendobj\n";

/// The SVG forms of the card's guard list, each served as `image/svg+xml`.
const SVGS: [(&str, &str); 6] = [
    ("bom.svg", "\u{feff}<svg xmlns=\"http://www.w3.org/2000/svg\"/>"),
    ("spaces.svg", "\n  \t<svg xmlns=\"http://www.w3.org/2000/svg\"/>"),
    (
        "prolog.svg",
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
    ),
    ("comment.svg", "<!-- logo --><svg/>"),
    (
        "doctype.svg",
        "<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\"><svg/>",
    ),
    (
        "script.svg",
        "<svg xmlns=\"http://www.w3.org/2000/svg\"><script>alert(document.cookie)</script></svg>",
    ),
];

fn write(root: &Path, rel: &str, content: &[u8]) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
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

struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl Answer {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }

    fn header(&self, name: header::HeaderName) -> &str {
        self.headers.get(name).map_or("", |v| v.to_str().unwrap())
    }
}

async fn call(app: &Router, request: Request<Body>) -> Answer {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    Answer {
        status,
        headers,
        body: body.to_vec(),
    }
}

async fn get(app: &Router, uri: &str) -> Answer {
    call(app, Request::get(uri).body(Body::empty()).unwrap()).await
}

/// The listed paths.
async fn listed(app: &Router) -> Vec<String> {
    let answer = get(app, "/api/attachments").await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.json()["truncated"], false);
    answer.json()["attachments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["path"].as_str().unwrap().to_string())
        .collect()
}

/// Every 200 carries these, whatever the type (ADR-026 § 5).
fn assert_safe_headers(answer: &Answer, uri: &str) {
    assert_eq!(
        answer.header(header::X_CONTENT_TYPE_OPTIONS),
        "nosniff",
        "{uri}"
    );
    assert!(
        answer
            .header(header::CONTENT_DISPOSITION)
            .starts_with("inline; filename=\""),
        "{uri}"
    );
    assert_eq!(
        answer.header(header::HeaderName::from_static(
            "cross-origin-resource-policy"
        )),
        "same-origin",
        "{uri}"
    );
    assert!(
        answer
            .header(header::CONTENT_SECURITY_POLICY)
            .starts_with("default-src 'none'"),
        "{uri}"
    );
    // The app's page is `credentialless`: a framed file must be too (card android-12).
    assert_eq!(
        answer.header(header::HeaderName::from_static(
            "cross-origin-embedder-policy"
        )),
        "credentialless",
        "{uri}"
    );
    assert_eq!(answer.header(header::CACHE_CONTROL), "private, no-cache");
    assert!(answer.headers.contains_key(header::ETAG), "{uri}");
}

#[tokio::test]
async fn allowed_files_are_listed_and_served_with_safe_headers() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let png = png();
    write(root, "attachments/photo.png", &png);
    write(root, "docs/paper.pdf", PDF);
    write(root, "assets/Été 2026.JPG", b"\xFF\xD8\xFF\xE0\0\x10JFIF");
    for (name, svg) in SVGS {
        write(root, &format!("svg/{name}"), svg.as_bytes());
    }
    write(root, "note.md", b"# Note\n\n![](attachments/photo.png)\n");
    // Never indexed: other types, hidden or ignored folders, temp files.
    write(root, "attachments/readme.txt", b"not an attachment");
    for hidden in [
        ".obsidian/x.png",
        "a/.hidden.png",
        ".git/x.png",
        "node_modules/x.png",
        ".hidden/x.pdf",
    ] {
        write(root, hidden, &png);
    }
    let app = app(root);

    let mut expected = vec![
        "assets/Été 2026.JPG".to_string(),
        "attachments/photo.png".into(),
        "docs/paper.pdf".into(),
    ];
    expected.extend(SVGS.iter().map(|(name, _)| format!("svg/{name}")));
    expected.sort();
    assert_eq!(listed(&app).await, expected);
    let list = get(&app, "/api/attachments").await.json();
    assert_eq!(
        list["attachments"][1],
        json!({ "path": "attachments/photo.png", "size": png.len() })
    );

    // An image: the whole file, streamed past the sniffed head.
    let uri = "/api/attachments/attachments/photo.png";
    let image = get(&app, uri).await;
    assert_eq!(image.status, StatusCode::OK);
    assert_eq!(image.body, png);
    assert_eq!(image.header(header::CONTENT_TYPE), "image/png");
    assert_eq!(image.header(header::CONTENT_LENGTH), png.len().to_string());
    assert_safe_headers(&image, uri);
    assert!(image
        .header(header::CONTENT_SECURITY_POLICY)
        .ends_with("; sandbox"));
    assert_eq!(
        image.header(header::CONTENT_DISPOSITION),
        "inline; filename=\"photo.png\"; filename*=UTF-8''photo.png"
    );

    // HEAD: the same headers, no body.
    let head = call(&app, Request::head(uri).body(Body::empty()).unwrap()).await;
    assert_eq!(head.status, StatusCode::OK);
    assert!(head.body.is_empty());
    assert_eq!(head.header(header::ETAG), image.header(header::ETAG));
    assert_eq!(head.header(header::CONTENT_TYPE), "image/png");

    // A PDF: no `sandbox`, the browsers' viewers refuse it.
    let uri = "/api/attachments/docs/paper.pdf";
    let pdf = get(&app, uri).await;
    assert_eq!(pdf.status, StatusCode::OK);
    assert_eq!(pdf.body, PDF);
    assert_eq!(pdf.header(header::CONTENT_TYPE), "application/pdf");
    assert_safe_headers(&pdf, uri);
    assert_eq!(
        pdf.header(header::CONTENT_SECURITY_POLICY),
        "default-src 'none'; frame-ancestors 'self'"
    );

    // A non-ASCII name, percent-encoded in the URL and in `filename*`.
    let uri = "/api/attachments/assets/%C3%89t%C3%A9%202026.JPG";
    let jpeg = get(&app, uri).await;
    assert_eq!(jpeg.status, StatusCode::OK);
    assert_eq!(jpeg.header(header::CONTENT_TYPE), "image/jpeg");
    assert_eq!(
        jpeg.header(header::CONTENT_DISPOSITION),
        "inline; filename=\"_t_ 2026.JPG\"; filename*=UTF-8''%C3%89t%C3%A9%202026.JPG"
    );

    // Every SVG, a scripted one included, is sandboxed.
    for (name, svg) in SVGS {
        let uri = format!("/api/attachments/svg/{name}");
        let answer = get(&app, &uri).await;
        assert_eq!(answer.status, StatusCode::OK, "{uri}");
        assert_eq!(
            answer.header(header::CONTENT_TYPE),
            "image/svg+xml",
            "{uri}"
        );
        assert_eq!(answer.body, svg.as_bytes());
        assert_safe_headers(&answer, &uri);
        assert_eq!(
            answer.header(header::CONTENT_SECURITY_POLICY),
            "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'self'; sandbox",
            "{uri}"
        );
    }

    // `Content-Type` never comes from the request.
    let asked = Request::get("/api/attachments/svg/script.svg?type=text/html")
        .header(header::ACCEPT, "text/html")
        .header(header::CONTENT_TYPE, "text/html")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        call(&app, asked).await.header(header::CONTENT_TYPE),
        "image/svg+xml"
    );
}

#[tokio::test]
async fn an_unchanged_file_answers_304() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "a.png", &png());
    let app = app(dir.path());
    let first = get(&app, "/api/attachments/a.png").await;
    let etag = first.header(header::ETAG).to_string();
    let again = Request::get("/api/attachments/a.png")
        .header(header::IF_NONE_MATCH, &etag)
        .body(Body::empty())
        .unwrap();
    let again = call(&app, again).await;
    assert_eq!(again.status, StatusCode::NOT_MODIFIED);
    assert!(again.body.is_empty());
    assert_eq!(again.header(header::ETAG), etag);
    assert_eq!(again.header(header::X_CONTENT_TYPE_OPTIONS), "nosniff");

    // A changed file has another tag.
    write(dir.path(), "a.png", b"\x89PNG\r\n\x1a\nchanged");
    let changed = Request::get("/api/attachments/a.png")
        .header(header::IF_NONE_MATCH, &etag)
        .body(Body::empty())
        .unwrap();
    let changed = call(&app, changed).await;
    assert_eq!(changed.status, StatusCode::OK);
    assert_ne!(changed.header(header::ETAG), etag);
}

#[tokio::test]
async fn paths_out_of_the_vault_or_hidden_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path().join("vault");
    write(&vault, "a/b.png", &png());
    write(dir.path(), "x.png", &png());
    write(&vault, ".git/config", b"[core]\n");
    write(&vault, ".obsidian/x.png", &png());
    write(&vault, "a/.hidden.png", &png());
    write(&vault, ".fluffmind-1-2.tmp", &png());
    let app = app(&vault);

    for uri in [
        "/api/attachments/../x.png",
        "/api/attachments/%2e%2e/x.png",
        "/api/attachments/a/../../x.png",
        "/api/attachments/a//b.png",
        "/api/attachments//etc/passwd",
        "/api/attachments/%2Fetc%2Fpasswd",
        "/api/attachments/C:x.png",
        "/api/attachments/a%5Cb.png",
        "/api/attachments/a/b.png%00",
        "/api/attachments/.git/config",
        "/api/attachments/.obsidian/x.png",
        "/api/attachments/a/.hidden.png",
        "/api/attachments/.fluffmind-1-2.tmp",
    ] {
        let status = get(&app, uri).await.status;
        assert!(
            status == StatusCode::BAD_REQUEST || status == StatusCode::NOT_FOUND,
            "{uri}: {status}"
        );
    }
    for uri in [
        "/api/attachments/.git/config",
        "/api/attachments/.obsidian/x.png",
        "/api/attachments/a/.hidden.png",
        "/api/attachments/.fluffmind-1-2.tmp",
    ] {
        assert_eq!(get(&app, uri).await.status, StatusCode::NOT_FOUND, "{uri}");
    }
    assert_eq!(
        get(&app, "/api/attachments/a/b.png").await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn files_outside_the_content_roots_are_not_served() {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "docs/in.png", &png());
    write(dir.path(), "src/out.png", &png());
    write(dir.path(), "out.png", &png());
    let app = app_with(dir.path(), &["docs"]);
    assert_eq!(listed(&app).await, ["docs/in.png"]);
    assert_eq!(
        get(&app, "/api/attachments/docs/in.png").await.status,
        StatusCode::OK
    );
    for uri in ["/api/attachments/src/out.png", "/api/attachments/out.png"] {
        assert_eq!(get(&app, uri).await.status, StatusCode::NOT_FOUND, "{uri}");
    }
}

#[cfg(unix)]
#[tokio::test]
async fn symlinks_are_never_followed() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path().join("vault");
    write(&vault, "attachments/real.png", &png());
    write(&vault, "images/inside.png", &png());
    write(dir.path(), "outside/secret.png", &png());
    symlink("/etc/hosts", vault.join("attachments/hosts.png")).unwrap();
    symlink(
        vault.join("attachments/real.png"),
        vault.join("attachments/alias.png"),
    )
    .unwrap();
    symlink(vault.join("images"), vault.join("linked")).unwrap();
    symlink(dir.path().join("outside"), vault.join("escape")).unwrap();
    let app = app(&vault);

    assert_eq!(
        listed(&app).await,
        ["attachments/real.png", "images/inside.png"]
    );
    for uri in [
        "/api/attachments/attachments/hosts.png",
        "/api/attachments/attachments/alias.png",
        "/api/attachments/linked/inside.png",
        "/api/attachments/escape/secret.png",
    ] {
        assert_eq!(get(&app, uri).await.status, StatusCode::NOT_FOUND, "{uri}");
    }
    assert_eq!(
        get(&app, "/api/attachments/attachments/real.png")
            .await
            .status,
        StatusCode::OK
    );

    // A symlinked `attachments/` folder (here to outside the vault).
    let other = dir.path().join("other");
    write(&other, "note.md", b"# Note\n");
    symlink(dir.path().join("outside"), other.join("attachments")).unwrap();
    let other_app = app_with(&other, &[]);
    assert!(listed(&other_app).await.is_empty());
    assert_eq!(
        get(&other_app, "/api/attachments/attachments/secret.png")
            .await
            .status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn the_content_must_match_the_extension() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "photo.png", b"<html><script>alert(1)</script></html>");
    write(root, "doc.png", PDF);
    write(
        root,
        "x.svg",
        b"<?xml version=\"1.0\"?><html xmlns=\"http://www.w3.org/1999/xhtml\"><script>alert(1)</script></html>",
    );
    write(
        root,
        "ns.svg",
        b"<svg xmlns=\"http://www.w3.org/1999/xhtml\"><script>alert(1)</script></svg>",
    );
    for other in ["x.exe", "x.html", "x.md", "x.svgz"] {
        write(root, other, &png());
    }
    let app = app(root);
    for uri in ["photo.png", "doc.png", "x.svg", "ns.svg"] {
        let answer = get(&app, &format!("/api/attachments/{uri}")).await;
        assert_eq!(answer.status, StatusCode::UNSUPPORTED_MEDIA_TYPE, "{uri}");
        assert_eq!(answer.header(header::CONTENT_TYPE), "application/json");
        assert!(!String::from_utf8_lossy(&answer.body).contains("script"));
    }
    for uri in ["x.exe", "x.html", "x.md", "x.svgz"] {
        let status = get(&app, &format!("/api/attachments/{uri}")).await.status;
        assert!(
            status == StatusCode::NOT_FOUND || status == StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "{uri}: {status}"
        );
    }
}

/// Polls the list until `check` holds (the watcher's event may take a moment).
async fn until_listed(app: &Router, check: impl Fn(&[String]) -> bool) -> Vec<String> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let paths = listed(app).await;
        if check(&paths) || tokio::time::Instant::now() > deadline {
            return paths;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn the_list_follows_files_changed_by_hand() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    write(&root, "note.md", b"# Note\n");
    write(&root, "attachments/readme.txt", b"not an attachment");
    let app = app(&root);
    assert!(listed(&app).await.is_empty());

    write(&root, "attachments/new.png", &png());
    let paths = until_listed(&app, |p| p == ["attachments/new.png"]).await;
    assert_eq!(paths, ["attachments/new.png"]);

    std::fs::rename(
        root.join("attachments/new.png"),
        root.join("attachments/renamed.png"),
    )
    .unwrap();
    let paths = until_listed(&app, |p| p == ["attachments/renamed.png"]).await;
    assert_eq!(paths, ["attachments/renamed.png"]);

    std::fs::remove_file(root.join("attachments/renamed.png")).unwrap();
    let paths = until_listed(&app, |p| p.is_empty()).await;
    assert!(paths.is_empty(), "{paths:?}");

    // The non-note file of the parity fixture stays out of every answer.
    for uri in [
        "/api/notes",
        "/api/graph",
        "/api/search?q=readme",
        "/api/attachments",
    ] {
        let answer = get(&app, uri).await;
        assert_eq!(answer.status, StatusCode::OK, "{uri}");
        assert!(
            !String::from_utf8_lossy(&answer.body).contains("readme"),
            "{uri}"
        );
    }
    assert_eq!(
        get(&app, "/api/attachments/attachments/readme.txt")
            .await
            .status,
        StatusCode::NOT_FOUND
    );
}
