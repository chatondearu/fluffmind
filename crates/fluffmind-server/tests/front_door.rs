//! The front door of a solo instance (PLAN-043 R4a): the UI's `/api/*` with Node's shapes,
//! its guards, the legacy proxy and the SPA fallback.

use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use fluffmind_server::api::Legacy;
use fluffmind_server::config::VaultEntry;
use fluffmind_server::server::{router, Config};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

fn entry(id: &str, path: &Path, roots: &[&str]) -> VaultEntry {
    VaultEntry {
        id: id.into(),
        path: path.to_path_buf(),
        content_roots: roots.iter().map(|r| r.to_string()).collect(),
        ..Default::default()
    }
}

fn app(vault: &Path) -> Router {
    router(Config {
        vaults: vec![entry("default", vault, &[])],
        ..Default::default()
    })
    .unwrap()
}

struct Answer {
    status: StatusCode,
    content_type: String,
    text: String,
}

impl Answer {
    fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or(Value::Null)
    }
}

async fn call(app: &Router, request: Request<Body>) -> Answer {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .map_or(String::new(), |v| v.to_str().unwrap().to_string());
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    Answer {
        status,
        content_type,
        text: String::from_utf8_lossy(&bytes).into_owned(),
    }
}

/// A browser-like JSON request (a write without a body still says JSON, as the UI does).
async fn send(app: &Router, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut request = Request::builder().method(method.clone()).uri(uri);
    if method != Method::GET {
        request = request.header(header::CONTENT_TYPE, "application/json");
    }
    let body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
    let answer = call(app, request.body(body).unwrap()).await;
    (answer.status, answer.json())
}

fn get(uri: &str) -> Request<Body> {
    Request::builder().uri(uri).body(Body::empty()).unwrap()
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn sha256(text: &str) -> String {
    fluffmind_server::vault::content_hash(text)
}

#[tokio::test]
async fn notes_and_folders_work_like_the_node_api() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let app = app(root);

    // Create: the UI sends the body and the frontmatter apart.
    let note = json!({ "id": "ideas", "content": "# Ideas\n", "frontmatter": { "tags": ["a"] } });
    let (status, body) = send(&app, Method::POST, "/api/notes", Some(note.clone())).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let file = read(&root.join("ideas.md"));
    assert_eq!(file, "---\ntags:\n  - a\n---\n# Ideas\n");
    assert_eq!(
        body,
        json!({ "committed": false, "pushed": false, "contentHash": sha256(&file) })
    );
    let (status, _) = send(&app, Method::POST, "/api/notes", Some(note)).await;
    assert_eq!(status, StatusCode::CONFLICT, "POST never overwrites");

    // Read: Node's shape without `html` (the browser renders the note).
    let (status, body) = send(&app, Method::GET, "/api/notes/ideas", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["note"],
        json!({ "id": "ideas", "title": "Ideas", "frontmatter": { "tags": ["a"] }, "content": "# Ideas\n" })
    );
    assert_eq!(body["backlinks"], json!([]));

    // A body-only save (the board page) keeps the frontmatter on disk.
    let (status, _) = send(
        &app,
        Method::PUT,
        "/api/notes/ideas",
        Some(json!({ "content": "# Ideas v2\n" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let file = read(&root.join("ideas.md"));
    assert_eq!(file, "---\ntags:\n  - a\n---\n# Ideas v2\n");

    // Optimistic concurrency: a stale hash is a 409 and leaves the file alone.
    let stale = json!({ "content": "lost", "expectedContentHash": sha256("other") });
    let (status, _) = send(&app, Method::PUT, "/api/notes/ideas", Some(stale)).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(read(&root.join("ideas.md")), file);
    let fresh = json!({ "content": "# Ideas v3\n", "frontmatter": {}, "expectedContentHash": sha256(&file) });
    let (status, body) = send(&app, Method::PUT, "/api/notes/ideas", Some(fresh)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["contentHash"], sha256("# Ideas v3\n"));
    assert_eq!(read(&root.join("ideas.md")), "# Ideas v3\n");

    for bad in [
        json!({}),
        json!({ "content": "x", "frontmatter": ["a"] }),
        json!({ "content": "x", "expectedContentHash": "abc" }),
    ] {
        let (status, _) = send(&app, Method::PUT, "/api/notes/ideas", Some(bad.clone())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
    }

    // Folders, and a move into one by `{ folder }`.
    let (status, body) = send(
        &app,
        Method::POST,
        "/api/folders",
        Some(json!({ "path": "/projects/" })),
    )
    .await;
    assert_eq!(
        (status, body),
        (StatusCode::OK, json!({ "path": "projects" }))
    );
    let (status, body) = send(
        &app,
        Method::PATCH,
        "/api/notes/ideas",
        Some(json!({ "folder": "projects" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["id"], "projects/ideas");
    let (status, body) = send(
        &app,
        Method::PATCH,
        "/api/folders/projects",
        Some(json!({ "newPath": "work" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["path"], "work");
    let (_, body) = send(&app, Method::GET, "/api/notes", None).await;
    assert_eq!(body["notes"][0]["id"], "work/ideas");
    assert_eq!(body["folders"], json!(["work"]));
    let (status, _) = send(&app, Method::GET, "/api/graph", None).await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = send(&app, Method::DELETE, "/api/folders/work", None).await;
    assert_eq!(status, StatusCode::CONFLICT, "not empty without recursive");
    let (status, _) = send(&app, Method::DELETE, "/api/notes/work/ideas", None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(&app, Method::DELETE, "/api/folders/work?recursive=1", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!root.join("work").exists());

    let (status, body) = send(&app, Method::GET, "/api/sync-status", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["snapshot"]["mode"], "off");
}

#[tokio::test]
async fn a_body_only_save_never_drops_a_frontmatter_it_cannot_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad.md");
    std::fs::write(&path, "---\na: [\n---\n# Bad\n").unwrap();
    let app = app(dir.path());
    let (status, _) = send(
        &app,
        Method::PUT,
        "/api/notes/bad",
        Some(json!({ "content": "x" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(read(&path), "---\na: [\n---\n# Bad\n");
}

#[tokio::test]
async fn writes_stay_inside_the_content_roots() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir(root.join("foam")).unwrap();
    std::fs::write(root.join("outside.md"), "# Out\n").unwrap();
    let app = router(Config {
        vaults: vec![entry("default", root, &["foam"])],
        ..Default::default()
    })
    .unwrap();

    let put = Some(json!({ "content": "x" }));
    assert_eq!(
        send(&app, Method::PUT, "/api/notes/foam/in", put.clone())
            .await
            .0,
        StatusCode::OK
    );
    for (method, uri, body) in [
        (Method::PUT, "/api/notes/foam-old/x", put.clone()),
        (Method::DELETE, "/api/notes/outside", None),
        (
            Method::PATCH,
            "/api/notes/foam/in",
            Some(json!({ "newId": "moved" })),
        ),
        (Method::POST, "/api/folders", Some(json!({ "path": "src" }))),
    ] {
        let (status, _) = send(&app, method.clone(), uri, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{method} {uri}");
    }
    assert!(root.join("outside.md").exists());
    assert!(root.join("foam/in.md").exists());
    assert!(!root.join("foam-old").exists() && !root.join("src").exists());
}

#[tokio::test]
async fn the_ui_api_keeps_the_csrf_and_rebinding_guards() {
    let dir = tempfile::tempdir().unwrap();
    let app = app(dir.path());

    // A form post from another site (no CORS preflight) is refused.
    let form = Request::post("/api/notes")
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::from(r#"{"id":"x","content":"x"}"#))
        .unwrap();
    assert_eq!(
        call(&app, form).await.status,
        StatusCode::UNSUPPORTED_MEDIA_TYPE
    );
    assert!(!dir.path().join("x.md").exists());
    // A rebound DNS name never reaches the vault, nor the UI.
    for uri in ["/api/notes", "/"] {
        let rebound = Request::get(uri)
            .header(header::HOST, "evil.example:8788")
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            call(&app, rebound).await.status,
            StatusCode::FORBIDDEN,
            "{uri}"
        );
    }

    // FLUFFMIND_ALLOW_OPEN=1: other hosts are let in on purpose; writes still need JSON.
    let open = router(Config {
        vaults: vec![entry("default", dir.path(), &[])],
        allow_open: true,
        ..Default::default()
    })
    .unwrap();
    let lan = Request::get("/api/notes")
        .header(header::HOST, "notes.lan:8788")
        .body(Body::empty())
        .unwrap();
    assert_eq!(call(&open, lan).await.status, StatusCode::OK);
    let form = Request::post("/api/notes")
        .header(header::HOST, "notes.lan:8788")
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::from(r#"{"id":"x","content":"x"}"#))
        .unwrap();
    assert_eq!(
        call(&open, form).await.status,
        StatusCode::UNSUPPORTED_MEDIA_TYPE
    );
}

#[tokio::test]
async fn the_ui_api_and_the_spa_need_the_bearer_token_when_one_is_set() {
    let dir = tempfile::tempdir().unwrap();
    let app = router(Config {
        vaults: vec![entry("default", dir.path(), &[])],
        token: Some("core-token".into()),
        ..Default::default()
    })
    .unwrap();
    for uri in [
        "/api/notes",
        "/api/graph",
        "/api/events",
        "/api/unported",
        "/",
    ] {
        assert_eq!(
            call(&app, get(uri)).await.status,
            StatusCode::UNAUTHORIZED,
            "{uri}"
        );
    }
    let write = Request::put("/api/notes/x")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"content":"x"}"#))
        .unwrap();
    assert_eq!(call(&app, write).await.status, StatusCode::UNAUTHORIZED);
    assert!(!dir.path().join("x.md").exists());
    let with_token = Request::get("/api/notes")
        .header(header::AUTHORIZATION, "Bearer core-token")
        .body(Body::empty())
        .unwrap();
    assert_eq!(call(&app, with_token).await.status, StatusCode::OK);
}

/// A stand-in for the Node server that echoes what it received.
async fn echo_server() -> String {
    let echo = Router::new().fallback(|request: Request<Body>| async move {
        let method = request.method().to_string();
        let uri = request.uri().to_string();
        let host = request
            .headers()
            .get(header::HOST)
            .map(|h| h.to_str().unwrap().to_string());
        let cookie = request
            .headers()
            .get(header::COOKIE)
            .map(|h| h.to_str().unwrap().to_string());
        let body = request.into_body().collect().await.unwrap().to_bytes();
        axum::Json(json!({
            "method": method,
            "uri": uri,
            "host": host,
            "cookie": cookie,
            "body": String::from_utf8_lossy(&body),
        }))
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, echo).await.unwrap() });
    format!("http://{address}")
}

#[tokio::test]
async fn unported_api_routes_go_to_the_legacy_server_or_404() {
    let dir = tempfile::tempdir().unwrap();
    let alone = app(dir.path());
    let (status, body) = send(&alone, Method::GET, "/api/deployment-info", None).await;
    assert_eq!(
        (status, body),
        (StatusCode::NOT_FOUND, json!({ "error": "Not found" }))
    );

    let legacy = echo_server().await;
    let app = router(Config {
        vaults: vec![entry("default", dir.path(), &[])],
        legacy: Some(Legacy::new(&legacy).unwrap()),
        ..Default::default()
    })
    .unwrap();
    let (status, body) = send(&app, Method::GET, "/api/deployment-info?x=1", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["uri"], "/api/deployment-info?x=1");
    assert_eq!(body["host"], legacy.trim_start_matches("http://"));
    // Its own cookies go through; the solo-lock session never does.
    let with_cookies = Request::get("/api/deployment-info")
        .header(header::COOKIE, "better-auth=1; fm_session=secret")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        call(&app, with_cookies).await.json()["cookie"],
        "better-auth=1"
    );
    // A route ported for other methods: the missing method is proxied too.
    let (_, body) = send(
        &app,
        Method::POST,
        "/api/notes/publish",
        Some(json!({ "id": "a" })),
    )
    .await;
    assert_eq!(body["method"], "POST");
    assert_eq!(body["body"], r#"{"id":"a"}"#);
    // Ported routes never reach it; the gate runs before the proxy.
    let (_, body) = send(&app, Method::GET, "/api/notes", None).await;
    assert_eq!(body, json!({ "notes": [], "folders": [] }));
    let form = Request::post("/api/sync/pull")
        .header(header::CONTENT_TYPE, "text/plain")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        call(&app, form).await.status,
        StatusCode::UNSUPPORTED_MEDIA_TYPE
    );

    let down = router(Config {
        vaults: vec![entry("default", dir.path(), &[])],
        legacy: Some(Legacy::new("http://127.0.0.1:1").unwrap()),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(
        send(&down, Method::GET, "/api/x", None).await.0,
        StatusCode::BAD_GATEWAY
    );
}

fn spa_app(vault: &Path, spa: Option<PathBuf>) -> Router {
    router(Config {
        vaults: vec![entry("default", vault, &[])],
        spa_dir: spa,
        ..Default::default()
    })
    .unwrap()
}

#[tokio::test]
async fn the_spa_is_served_with_a_shell_fallback() {
    let vault = tempfile::tempdir().unwrap();
    let spa = tempfile::tempdir().unwrap();
    std::fs::write(spa.path().join("index.html"), "<div id=__nuxt>index</div>").unwrap();
    std::fs::write(spa.path().join("200.html"), "<div id=__nuxt>shell</div>").unwrap();
    std::fs::create_dir(spa.path().join("_nuxt")).unwrap();
    std::fs::write(spa.path().join("_nuxt/app.js"), "console.log(1)").unwrap();
    std::fs::write(vault.path().join("secret.md"), "# Secret").unwrap();
    let app = spa_app(vault.path(), Some(spa.path().to_path_buf()));

    let index = call(&app, get("/")).await;
    assert_eq!(
        (index.status, index.text.as_str()),
        (StatusCode::OK, "<div id=__nuxt>shell</div>")
    );
    assert!(index.content_type.starts_with("text/html"));
    let page = call(&app, get("/index.html")).await;
    assert_eq!(page.text, "<div id=__nuxt>index</div>");
    let route = call(&app, get("/notes/projects/v1.2")).await;
    assert_eq!(
        (route.status, route.text.as_str()),
        (StatusCode::OK, "<div id=__nuxt>shell</div>")
    );
    let script = call(&app, get("/_nuxt/app.js")).await;
    assert_eq!(script.status, StatusCode::OK);
    assert!(script.content_type.starts_with("text/javascript"));
    assert_eq!(
        call(&app, get("/_nuxt/missing.js")).await.status,
        StatusCode::NOT_FOUND
    );
    // Source maps never leave the build, even when one is there.
    std::fs::write(spa.path().join("_nuxt/app.js.map"), "{}").unwrap();
    assert_eq!(
        call(&app, get("/_nuxt/app.js.map")).await.status,
        StatusCode::NOT_FOUND
    );
    // Nothing outside the build: the shell answers instead.
    for uri in ["/../secret.md", "/%2e%2e/secret.md", "/_nuxt/..%2Fapp.js"] {
        let answer = call(&app, get(uri)).await;
        assert!(!answer.text.contains("Secret"), "{uri}");
    }
    // The core's own paths stay JSON 404s.
    let core = call(&app, get("/core/v1/nope")).await;
    assert_eq!(
        (core.status, core.json()),
        (StatusCode::NOT_FOUND, json!({ "error": "Not found" }))
    );

    let unbuilt = spa_app(vault.path(), Some(vault.path().join("missing")));
    let answer = call(&unbuilt, get("/")).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    assert!(answer.text.contains("generate"), "{}", answer.text);
}

/// Reads SSE `data:` lines until `count` arrived or `wait` ran out.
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

#[tokio::test]
async fn events_replace_the_websocket_for_the_ui_vault_only() {
    let ui = tempfile::tempdir().unwrap();
    let other = tempfile::tempdir().unwrap();
    let app = router(Config {
        vaults: vec![
            entry("notes", ui.path(), &[]),
            entry("work", other.path(), &[]),
        ],
        ..Default::default()
    })
    .unwrap();
    let response = app.clone().oneshot(get("/api/events")).await.unwrap();
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/event-stream"
    );
    let mut stream = response.into_body();

    let put = Some(json!({ "content": "x" }));
    send(
        &app,
        Method::PUT,
        "/core/v1/vaults/work/notes/w",
        put.clone(),
    )
    .await;
    send(&app, Method::PUT, "/api/notes/a", put).await;
    send(
        &app,
        Method::POST,
        "/api/folders",
        Some(json!({ "path": "f" })),
    )
    .await;
    let wait = std::time::Duration::from_millis(500);
    assert_eq!(
        next_events(&mut stream, 3, wait).await,
        [
            json!({ "type": "vault-invalidate", "workspaceId": "notes", "reason": "note-write", "noteId": "a" }),
            json!({ "type": "vault-invalidate", "workspaceId": "notes", "reason": "index" }),
        ]
    );
}
