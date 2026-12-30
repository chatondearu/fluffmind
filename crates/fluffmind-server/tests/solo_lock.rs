//! The solo lock (PLAN-043 R4b): nothing but `/health` and the lock page answers without a
//! session, the login sets a session cookie, failed logins lock out.

use std::net::SocketAddr;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use fluffmind_server::auth::{hash_secret, Lock, Secret};
use fluffmind_server::config::VaultEntry;
use fluffmind_server::server::{router, Config};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

const PIN: &str = "424242";
const PASSWORD: &str = "correct horse";

struct Fixture {
    vault: tempfile::TempDir,
    data: tempfile::TempDir,
    app: Router,
}

fn locked(secret: Secret, value: &str, token: Option<&str>, secure_cookie: bool) -> Fixture {
    let vault = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let spa = vault.path().join(".spa");
    std::fs::create_dir_all(spa.join("_nuxt")).unwrap();
    std::fs::write(spa.join("200.html"), "<div id=__nuxt>the app</div>").unwrap();
    std::fs::write(spa.join("_nuxt/app.js"), "console.log('the app')").unwrap();
    std::fs::write(spa.join("manifest.webmanifest"), "{\"name\":\"Fluffmind\"}").unwrap();
    std::fs::write(vault.path().join("secret.md"), "# Secret note\n").unwrap();
    std::fs::write(vault.path().join("secret.png"), b"\x89PNG\r\n\x1a\n").unwrap();
    std::fs::write(vault.path().join("page.html"), "<p>page</p>").unwrap();
    // As `fluffmind serve` does: the lock comes from the data dir's fluffmind.toml.
    let lock = Lock::new(secret, value).unwrap();
    let toml = format!(
        "[auth]\nmode = \"{}\"\nhash = \"{}\"\n",
        secret.name(),
        lock.hash
    );
    std::fs::write(data.path().join("fluffmind.toml"), toml).unwrap();
    let app = router(Config {
        vaults: vec![VaultEntry {
            id: "default".into(),
            path: vault.path().to_path_buf(),
            ..Default::default()
        }],
        token: token.map(str::to_string),
        spa_dir: Some(spa),
        lock: Some(lock),
        data_dir: Some(data.path().to_path_buf()),
        secure_cookie,
        // A session ended by `fluffmind set-pin` (another process) closes its streams soon.
        session_recheck: Some(std::time::Duration::from_millis(100)),
        ..Default::default()
    })
    .unwrap();
    Fixture { vault, data, app }
}

struct Answer {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    text: String,
}

async fn call(app: &Router, request: Request<Body>) -> Answer {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    Answer {
        status,
        headers,
        text: String::from_utf8_lossy(&bytes).into_owned(),
    }
}

/// A browser-like request: writes say JSON (an attachment upload sends a PNG's raw bytes),
/// `cookie` is sent when given.
fn request(method: &Method, uri: &str, body: Option<Value>, cookie: Option<&str>) -> Request<Body> {
    let mut builder = Request::builder().method(method.clone()).uri(uri);
    let upload = method == Method::POST
        && (uri.starts_with("/api/attachments?") || uri.ends_with("/import"));
    if upload {
        builder = builder.header(header::CONTENT_TYPE, "application/octet-stream");
    } else if method != Method::GET && method != Method::HEAD {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    if let Some(cookie) = cookie {
        builder = builder.header(header::COOKIE, cookie);
    }
    let body = match (upload, body) {
        (true, _) => Body::from(&b"\x89PNG\r\n\x1a\nuploaded"[..]),
        (false, body) => body.map_or_else(Body::empty, |b| Body::from(b.to_string())),
    };
    builder.body(body).unwrap()
}

fn login_from(value: &str, peer: [u8; 4]) -> Request<Body> {
    let mut request = request(
        &Method::POST,
        "/login",
        Some(json!({ "secret": value })),
        None,
    );
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from((peer, 50000))));
    request
}

async fn login(app: &Router, value: &str) -> Answer {
    call(app, login_from(value, [127, 0, 0, 1])).await
}

/// `fm_session=<token>` from a successful login.
fn session_cookie(answer: &Answer) -> String {
    let set = answer.headers[header::SET_COOKIE].to_str().unwrap();
    set.split(';').next().unwrap().to_string()
}

/// Every route the server has, ported or not, and the SPA paths. Keep this list complete:
/// it is the proof that nothing answers without a session.
fn every_route() -> Vec<(Method, &'static str, Option<Value>)> {
    let note = Some(json!({ "content": "pwned" }));
    let get = Method::GET;
    vec![
        (get.clone(), "/api/notes", None),
        (
            Method::POST,
            "/api/notes",
            Some(json!({ "id": "x", "content": "pwned" })),
        ),
        (get.clone(), "/api/notes/secret", None),
        (Method::PUT, "/api/notes/secret", note.clone()),
        (
            Method::PATCH,
            "/api/notes/secret",
            Some(json!({ "newId": "moved" })),
        ),
        (Method::DELETE, "/api/notes/secret", None),
        (Method::POST, "/api/folders", Some(json!({ "path": "f" }))),
        (
            Method::PATCH,
            "/api/folders/f",
            Some(json!({ "newPath": "g" })),
        ),
        (Method::DELETE, "/api/folders/f", None),
        (get.clone(), "/api/graph", None),
        (get.clone(), "/api/search?q=secret", None),
        (get.clone(), "/api/daily-template", None),
        (get.clone(), "/api/sync-status", None),
        (Method::POST, "/api/sync/snapshot", None),
        (get.clone(), "/api/events", None),
        // ADR-026: attachments.
        (get.clone(), "/api/attachments", None),
        (get.clone(), "/api/attachments/secret.png", None),
        (Method::HEAD, "/api/attachments/secret.png", None),
        (Method::POST, "/api/attachments?name=up.png", None),
        (Method::POST, "/api/attachments?name=in.png&folder=f", None),
        // ADR-029 § 3: a move.
        (
            Method::PATCH,
            "/api/attachments/secret.png",
            Some(json!({ "newPath": "moved/secret.png" })),
        ),
        // Last of them: it removes the file the rows above read.
        (Method::DELETE, "/api/attachments/secret.png", None),
        // ADR-033: vault HTML pages.
        (get.clone(), "/api/pages", None),
        (get.clone(), "/api/pages/page.html", None),
        (Method::HEAD, "/api/pages/page.html", None),
        (
            Method::PUT,
            "/api/pages/page.html",
            Some(json!({ "text": "x", "expectedContentHash": "0" })),
        ),
        // ADR-033: public page links are the owner's (the public GETs under `/s/` are not
        // here: they need no session).
        (get.clone(), "/api/vaults/default/pages/links", None),
        (
            Method::POST,
            "/api/vaults/default/pages/links",
            Some(json!({ "path": "page.html" })),
        ),
        (
            Method::DELETE,
            "/api/vaults/default/pages/links/x",
            Some(json!({})),
        ),
        // ADR-036 § 9: the version history.
        (get.clone(), "/api/history?id=secret", None),
        (get.clone(), "/api/history/1", None),
        (
            Method::POST,
            "/api/history/1/restore",
            Some(json!({ "expectedContentHash": "0" })),
        ),
        (Method::DELETE, "/api/history/1", None),
        (Method::DELETE, "/api/history?id=secret", None),
        // ADR-036 § 9: Recently deleted.
        (get.clone(), "/api/trash", None),
        (get.clone(), "/api/trash/1", None),
        (get.clone(), "/api/trash/1/files/secret.md", None),
        (Method::POST, "/api/trash/1/restore", Some(json!({}))),
        (Method::DELETE, "/api/trash/1", None),
        (Method::POST, "/api/trash/empty", Some(json!({}))),
        (get.clone(), "/api/deployment-info", None),
        (
            Method::POST,
            "/api/notes/publish",
            Some(json!({ "id": "secret" })),
        ),
        (get.clone(), "/core/v1/events", None),
        (get.clone(), "/core/v1/vaults/default/notes", None),
        (get.clone(), "/core/v1/vaults/default/graph", None),
        (get.clone(), "/core/v1/vaults/default/search?q=secret", None),
        (get.clone(), "/core/v1/vaults/default/notes/secret", None),
        (
            Method::PUT,
            "/core/v1/vaults/default/notes/secret",
            note.clone(),
        ),
        (
            Method::PATCH,
            "/core/v1/vaults/default/notes/secret",
            Some(json!({ "newId": "moved" })),
        ),
        (Method::DELETE, "/core/v1/vaults/default/notes/secret", None),
        (
            Method::POST,
            "/core/v1/vaults/default/folders",
            Some(json!({ "path": "f" })),
        ),
        (
            Method::PATCH,
            "/core/v1/vaults/default/folders/f",
            Some(json!({ "newPath": "g" })),
        ),
        (Method::DELETE, "/core/v1/vaults/default/folders/f", None),
        (get.clone(), "/core/v1/vaults/default/snapshot", None),
        (Method::POST, "/core/v1/vaults/default/snapshot", None),
        (Method::POST, "/logout", None),
        // R5a: answered in every mode, or team-mode routes that a solo lock still gates.
        (get.clone(), "/api/session", None),
        (get.clone(), "/api/vaults", None),
        (get.clone(), "/api/vaults/default/grants", None),
        (
            Method::POST,
            "/api/vaults/default/invitations",
            Some(json!({ "role": "read" })),
        ),
        // R5c.
        (get.clone(), "/api/vaults/default/prefs/pins", None),
        (
            Method::PUT,
            "/api/vaults/default/prefs/pins",
            Some(json!({ "pins": ["secret"] })),
        ),
        // Card android-3: a vault's export and import.
        (get.clone(), "/api/vaults/default/export", None),
        (Method::POST, "/api/vaults/default/import", None),
        // PRD-049 § 9 D12: the templates of a vault.
        (get.clone(), "/api/vaults/default/templates/files", None),
        (
            get.clone(),
            "/api/vaults/default/templates/files/templates/a.md",
            None,
        ),
        // R6: agent access of a vault (its owner) and the agent routes (a token only).
        (get.clone(), "/api/vaults/default/agent", None),
        (
            Method::PATCH,
            "/api/vaults/default/agent",
            Some(json!({ "agentEnabled": true })),
        ),
        (
            Method::POST,
            "/api/vaults/default/agent/tokens",
            Some(json!({ "name": "n", "scope": "write" })),
        ),
        (Method::DELETE, "/api/vaults/default/agent/tokens/x", None),
        // Card A4: app-wide Settings → Agents (a session, never an agent token).
        (get.clone(), "/api/agent/vaults", None),
        // Card A5: the agent service switch (a desktop only: an unknown route here).
        (get.clone(), "/api/system/agent-service", None),
        (
            Method::PUT,
            "/api/system/agent-service",
            Some(json!({ "on": true })),
        ),
        // Card A8: the command on PATH (a desktop only: an unknown route here).
        (get.clone(), "/api/system/cli-path", None),
        (Method::POST, "/api/system/cli-path", Some(json!({}))),
        (Method::DELETE, "/api/system/cli-path", Some(json!({}))),
        // The AppImage's menu entry (an unknown route here).
        (get.clone(), "/api/system/menu-entry", None),
        (Method::POST, "/api/system/menu-entry", Some(json!({}))),
        (Method::DELETE, "/api/system/menu-entry", Some(json!({}))),
        // PRD-049 § 6: a vault's templates folder (its owner).
        (
            Method::PUT,
            "/api/vaults/default/templates",
            Some(json!({ "templates": "meta/templates" })),
        ),
        // ADR-036 § 9: a vault's version retention.
        (get.clone(), "/api/vaults/default/history/settings", None),
        (
            Method::PUT,
            "/api/vaults/default/history/settings",
            Some(json!({ "days": 90 })),
        ),
        // ADR-031 § 1: modules (the list, the instance switch, a vault switch).
        (get.clone(), "/api/modules", None),
        (
            Method::PUT,
            "/api/admin/modules/x",
            Some(json!({ "enabled": true })),
        ),
        (
            Method::PUT,
            "/api/vaults/default/modules/x",
            Some(json!({ "enabled": true })),
        ),
        // ADR-031 § 2–3: sync targets (card sync-1).
        (get.clone(), "/api/vaults/default/sync/targets", None),
        (
            Method::POST,
            "/api/vaults/default/sync/targets",
            Some(json!({ "id": "x", "kind": "folder", "mode": "backup" })),
        ),
        (
            Method::PATCH,
            "/api/vaults/default/sync/targets/x",
            Some(json!({ "interval": 10 })),
        ),
        (
            Method::DELETE,
            "/api/vaults/default/sync/targets/x",
            Some(json!({})),
        ),
        (
            Method::POST,
            "/api/vaults/default/sync/targets/x/run",
            Some(json!({})),
        ),
        (
            Method::POST,
            "/api/vaults/default/sync/targets/x/probe",
            Some(json!({})),
        ),
        (
            Method::POST,
            "/api/vaults/default/sync/targets/x/confirm",
            Some(json!({})),
        ),
        (
            get.clone(),
            "/api/vaults/default/sync/targets/x/conflicts",
            None,
        ),
        // Test connection before a save (card sync-4).
        (
            Method::POST,
            "/api/vaults/default/sync/probe",
            Some(json!({ "kind": "folder" })),
        ),
        // The vault's encryption key (card sync-5).
        (get.clone(), "/api/vaults/default/sync/key", None),
        (
            Method::POST,
            "/api/vaults/default/sync/key",
            Some(json!({})),
        ),
        (
            Method::DELETE,
            "/api/vaults/default/sync/key",
            Some(json!({})),
        ),
        (get.clone(), "/api/agent/workspace", None),
        (get.clone(), "/api/agent/notes/search?q=secret", None),
        (get.clone(), "/api/agent/notes/secret", None),
        (get.clone(), "/api/agent/notes/secret/backlinks", None),
        (Method::PUT, "/api/agent/notes/secret", note),
        // Agent API 2 (card agents-2-api-gaps).
        (get.clone(), "/api/agent/notes?where=status%3Dready", None),
        (
            Method::POST,
            "/api/agent/notes",
            Some(json!({ "id": "pwned", "content": "pwned" })),
        ),
        (
            Method::PATCH,
            "/api/agent/notes/secret/frontmatter",
            Some(json!({ "set": { "a": 1 }, "expectedContentHash": "0".repeat(64) })),
        ),
        (
            Method::POST,
            "/api/agent/notes/secret/move",
            Some(json!({ "to": "pwned" })),
        ),
        (get.clone(), "/api/agent/graph", None),
        // Agent API 3 (card history-6).
        (get.clone(), "/api/agent/versions?id=secret", None),
        (
            Method::POST,
            "/api/agent/versions/1/restore",
            Some(json!({ "id": "secret", "expectedContentHash": "0".repeat(64) })),
        ),
        (
            Method::POST,
            "/api/agent/tasks",
            Some(json!({ "content": "pwned" })),
        ),
        (
            Method::POST,
            "/api/mcp",
            Some(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })),
        ),
        (get.clone(), "/api/admin/users", None),
        (
            Method::PUT,
            "/api/admin/vaults/x",
            Some(json!({ "path": "/" })),
        ),
        // UI-9: the lock from Settings (no `current`: 400 with a session, nothing changes),
        // and the team-mode routes of Settings, which a solo lock still gates.
        (
            Method::PUT,
            "/api/lock",
            Some(json!({ "mode": "pin", "secret": "999999" })),
        ),
        (get.clone(), "/api/account/git-identity", None),
        (
            Method::PUT,
            "/api/account/git-identity",
            Some(json!({ "name": "pwned", "email": "a@b" })),
        ),
        (get.clone(), "/api/sessions", None),
        (Method::DELETE, "/api/sessions/x", None),
        (Method::POST, "/api/sessions/revoke-all", None),
        (
            Method::POST,
            "/api/account/password",
            Some(json!({ "current": PIN, "password": "a new password" })),
        ),
        // GitHub vaults: deploy keys, branches and clone (admin), status and updates (owner).
        (get.clone(), "/api/admin/vaults/x/key", None),
        (Method::POST, "/api/admin/vaults/x/key", None),
        (Method::DELETE, "/api/admin/vaults/x/key", None),
        (
            Method::POST,
            "/api/admin/vaults/x/branches",
            Some(json!({ "url": "https://github.com/o/r" })),
        ),
        (
            Method::POST,
            "/api/admin/vaults/x/clone",
            Some(json!({ "url": "https://github.com/o/r", "branch": "main", "path": "/tmp/x" })),
        ),
        (
            Method::PATCH,
            "/api/admin/vaults/default/git",
            Some(json!({ "update": "notify" })),
        ),
        (get.clone(), "/api/vaults/default/git", None),
        (Method::POST, "/api/vaults/default/git/check", None),
        (Method::POST, "/api/vaults/default/git/apply", None),
        // ADR-034 § 5: claim the vault's Git writer (owner).
        (Method::POST, "/api/vaults/default/git/claim", None),
        (get.clone(), "/api/admin/invitations", None),
        (Method::DELETE, "/api/admin/invitations/1", None),
        (Method::POST, "/api/admin/users/1/password-link", None),
        (Method::POST, "/api/admin/users/1/sign-out", None),
        // RS1: the solo owner's device credentials (PRD-045 Q6).
        (get.clone(), "/api/devices", None),
        (Method::DELETE, "/api/devices/x", None),
        // RS2: remote servers (a loopback instance; none of these bodies reaches the network).
        (get.clone(), "/api/remotes", None),
        (
            Method::POST,
            "/api/remotes",
            Some(json!({ "url": "ftp://x", "secret": "x" })),
        ),
        (
            Method::PATCH,
            "/api/remotes/x",
            Some(json!({ "name": "n" })),
        ),
        (Method::DELETE, "/api/remotes/x", None),
        (
            Method::POST,
            "/api/remotes/x/sign-in",
            Some(json!({ "secret": "x" })),
        ),
        (get.clone(), "/invite/0000", None),
        (get.clone(), "/password/0000", None),
        (get.clone(), "/", None),
        (get.clone(), "/index.html", None),
        (get.clone(), "/notes/secret", None),
        (get.clone(), "/_nuxt/app.js", None),
        (Method::HEAD, "/", None),
    ]
}

#[tokio::test]
async fn every_route_but_health_and_login_needs_a_session() {
    let fixture = locked(Secret::Pin, PIN, None, false);
    let app = &fixture.app;

    for (method, uri, body) in every_route() {
        for cookie in [None, Some("fm_session=forged")] {
            let answer = call(app, request(&method, uri, body.clone(), cookie)).await;
            assert_eq!(
                answer.status,
                StatusCode::UNAUTHORIZED,
                "{method} {uri} {cookie:?}"
            );
            // Nothing of the vault or of the app leaks: pages get the lock screen.
            assert!(!answer.text.contains("Secret note"), "{method} {uri}");
            assert!(!answer.text.contains("the app"), "{method} {uri}");
        }
    }
    let page = call(app, request(&Method::GET, "/notes/secret", None, None)).await;
    assert!(page.text.contains("id=\"unlock\""), "{}", page.text);
    assert_eq!(
        call(app, request(&Method::GET, "/api/notes", None, None))
            .await
            .text,
        r#"{"error":"Unauthorized"}"#
    );
    // No write got through.
    let root = fixture.vault.path();
    assert_eq!(
        std::fs::read_to_string(root.join("secret.md")).unwrap(),
        "# Secret note\n"
    );
    assert!(!root.join("x.md").exists() && !root.join("f").exists());
    assert!(!root.join("attachments").exists() && root.join("secret.png").exists());
    assert!(!root.join("moved").exists());

    // The public ones.
    let health = call(app, request(&Method::GET, "/health", None, None)).await;
    assert_eq!(health.status, StatusCode::OK);
    // The installable app's manifest (static, no data); other build files stay locked.
    let manifest = call(
        app,
        request(&Method::GET, "/manifest.webmanifest", None, None),
    )
    .await;
    assert_eq!(
        (manifest.status, manifest.text.as_str()),
        (StatusCode::OK, "{\"name\":\"Fluffmind\"}")
    );
    let script = call(app, request(&Method::GET, "/_nuxt/app.js", None, None)).await;
    assert_eq!(script.status, StatusCode::UNAUTHORIZED);
    let page = call(app, request(&Method::GET, "/login", None, None)).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.text.contains("id=\"unlock\"") && page.text.contains("--fm-primary"));
    let bad = call(app, request(&Method::POST, "/login", Some(json!({})), None)).await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);

    // With a session every route answers again, except the agent routes: a token only.
    let cookie = session_cookie(&login(app, PIN).await);
    for (method, uri, body) in every_route() {
        if uri == "/logout" || uri.ends_with("events") {
            continue; // ends the session / never ends
        }
        let agent =
            uri == "/api/mcp" || (uri.starts_with("/api/agent/") && uri != "/api/agent/vaults");
        let answer = call(app, request(&method, uri, body, Some(&cookie))).await;
        assert_eq!(
            answer.status == StatusCode::UNAUTHORIZED,
            agent,
            "{method} {uri}: {}",
            answer.text
        );
    }
    let app_page = call(app, request(&Method::GET, "/", None, Some(&cookie))).await;
    assert!(app_page.text.contains("the app"));
}

/// ADR-033: the two public GETs of a page link are never a 401, on a PIN or password lock,
/// with no credential, a forged cookie or a device credential.
#[tokio::test]
async fn a_public_page_link_is_never_a_401() {
    for (secret, value) in [(Secret::Password, PASSWORD), (Secret::Pin, PIN)] {
        let fixture = locked(secret, value, None, false);
        let app = &fixture.app;
        let device = device_token(app, value, "Laptop").await;
        // A client address per request: failed lookups are limited per client.
        let mut client = 0;
        for uri in ["/s/unknown", "/s/v/unknown"] {
            for method in [Method::GET, Method::HEAD] {
                for mut request in [
                    request(&method, uri, None, None),
                    request(&method, uri, None, Some("fm_session=forged")),
                    bearer(&method, uri, None, &device),
                ] {
                    client += 1;
                    request
                        .extensions_mut()
                        .insert(ConnectInfo(SocketAddr::from((
                            [203, 0, 113, client],
                            50000,
                        ))));
                    let answer = call(app, request).await;
                    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{method} {uri}");
                    assert!(!answer.text.contains("the app"), "{uri}");
                    assert!(!answer.headers.contains_key(header::SET_COOKIE), "{uri}");
                }
            }
        }
    }
}

/// ADR-026: attachments answer a session; an agent token is no credential there (§ 9).
#[tokio::test]
async fn attachments_need_a_session_and_never_take_an_agent_token() {
    let fixture = locked(Secret::Password, PASSWORD, None, false);
    let app = &fixture.app;
    let store = fluffmind_server::auth::Store::open(fixture.data.path()).unwrap();
    store.set_agent_enabled("default", true).unwrap();
    let (_, agent) = store
        .create_agent_token("default", "agent", fluffmind_server::team::Role::Read, None)
        .unwrap();
    // A working agent token…
    let workspace = call(
        app,
        bearer(&Method::GET, "/api/agent/workspace", None, &agent),
    )
    .await;
    assert_eq!(workspace.status, StatusCode::OK, "{}", workspace.text);
    // …opens no attachment, nor uploads or deletes one.
    for (method, uri) in [
        (Method::GET, "/api/attachments"),
        (Method::GET, "/api/attachments/secret.png"),
        (Method::POST, "/api/attachments?name=agent.png"),
        (Method::PATCH, "/api/attachments/secret.png"),
        (Method::DELETE, "/api/attachments/secret.png"),
    ] {
        let body = (method == Method::PATCH).then(|| json!({ "newPath": "agent.png" }));
        let answer = call(app, bearer(&method, uri, body, &agent)).await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
    assert!(!fixture.vault.path().join("attachments").exists());
    assert!(fixture.vault.path().join("secret.png").exists());
    let cookie = session_cookie(&login(app, PASSWORD).await);
    let list = call(
        app,
        request(&Method::GET, "/api/attachments", None, Some(&cookie)),
    )
    .await;
    assert_eq!(
        json_of(&list),
        json!({ "attachments": [{ "path": "secret.png", "size": 8 }], "truncated": false })
    );
    let image = call(
        app,
        request(
            &Method::GET,
            "/api/attachments/secret.png",
            None,
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(image.status, StatusCode::OK);
    assert_eq!(image.headers[header::CONTENT_TYPE], "image/png");
    // The owner uploads (card A1b).
    let uploaded = call(
        app,
        request(
            &Method::POST,
            "/api/attachments?name=mine.png",
            None,
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(uploaded.status, StatusCode::CREATED, "{}", uploaded.text);
    assert_eq!(json_of(&uploaded)["path"], "attachments/mine.png");
}

#[tokio::test]
async fn login_sets_a_strict_http_only_cookie_and_logout_ends_it() {
    let fixture = locked(Secret::Password, PASSWORD, None, false);
    let app = &fixture.app;

    let wrong = login(app, "not the password").await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
    assert!(wrong.headers.get(header::SET_COOKIE).is_none());

    let ok = login(app, PASSWORD).await;
    assert_eq!(ok.status, StatusCode::OK);
    let set = ok.headers[header::SET_COOKIE].to_str().unwrap();
    for attribute in ["HttpOnly", "SameSite=Strict", "Path=/"] {
        assert!(set.contains(attribute), "{set}");
    }
    assert!(
        !set.contains("Secure"),
        "loopback: plain HTTP must keep working"
    );
    let cookie = session_cookie(&ok);
    let notes = call(
        app,
        request(&Method::GET, "/api/notes", None, Some(&cookie)),
    )
    .await;
    assert_eq!(notes.status, StatusCode::OK);

    let out = call(app, request(&Method::POST, "/logout", None, Some(&cookie))).await;
    assert_eq!(out.status, StatusCode::OK);
    assert!(out.headers[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .contains("Max-Age=0"));
    let after = call(
        app,
        request(&Method::GET, "/api/notes", None, Some(&cookie)),
    )
    .await;
    assert_eq!(after.status, StatusCode::UNAUTHORIZED);

    // A login form post from another site is refused like any other write.
    let form = Request::post("/login")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(format!("secret={PASSWORD}")))
        .unwrap();
    assert_eq!(
        call(app, form).await.status,
        StatusCode::UNSUPPORTED_MEDIA_TYPE
    );

    // Served over the network: the cookie is `Secure`.
    let remote = locked(Secret::Password, PASSWORD, None, true);
    let set = login(&remote.app, PASSWORD).await.headers[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .to_string();
    assert!(set.ends_with("; Secure"), "{set}");
}

#[tokio::test]
async fn parallel_guesses_get_five_checks_and_no_more() {
    let fixture = locked(Secret::Pin, PIN, None, false);
    let guesses = (0..20).map(|i| {
        let app = fixture.app.clone();
        tokio::spawn(async move {
            call(&app, login_from(&format!("{:06}", i), [127, 0, 0, 1]))
                .await
                .status
        })
    });
    let mut statuses = Vec::new();
    for guess in guesses {
        statuses.push(guess.await.unwrap());
    }
    let wrong = statuses
        .iter()
        .filter(|s| **s == StatusCode::UNAUTHORIZED)
        .count();
    let refused = statuses
        .iter()
        .filter(|s| **s == StatusCode::TOO_MANY_REQUESTS)
        .count();
    assert_eq!((wrong, refused), (5, 15), "{statuses:?}");
}

#[tokio::test]
async fn a_new_pin_set_while_running_applies_at_once() {
    let fixture = locked(Secret::Pin, PIN, None, false);
    let new = Lock::new(Secret::Pin, "135790").unwrap();
    fluffmind_server::config::save_lock(fixture.data.path(), &new)
        .await
        .unwrap();
    assert_eq!(
        login(&fixture.app, PIN).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(login(&fixture.app, "135790").await.status, StatusCode::OK);

    // A switch to a password needs a restart (other bind rules): no login until then.
    let password = Lock::new(Secret::Password, PASSWORD).unwrap();
    fluffmind_server::config::save_lock(fixture.data.path(), &password)
        .await
        .unwrap();
    for value in [PASSWORD, PIN, "135790"] {
        let answer = login(&fixture.app, value).await;
        assert_eq!(answer.status, StatusCode::SERVICE_UNAVAILABLE, "{value}");
    }
}

#[tokio::test]
async fn five_wrong_pins_lock_out_even_the_right_pin() {
    let fixture = locked(Secret::Pin, PIN, None, false);
    let app = &fixture.app;
    for _ in 0..5 {
        assert_eq!(login(app, "000000").await.status, StatusCode::UNAUTHORIZED);
    }
    // Every client shares the PIN's lockout.
    let locked_out = call(app, login_from(PIN, [10, 0, 0, 9])).await;
    assert_eq!(locked_out.status, StatusCode::TOO_MANY_REQUESTS);
    let wait: u64 = locked_out.headers[header::RETRY_AFTER]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=31).contains(&wait), "{wait}");
    assert!(locked_out.headers.get(header::SET_COOKIE).is_none());
}

#[tokio::test]
async fn a_wrong_pin_says_the_tries_left_then_the_lockout() {
    // The lock page shows both (UI-8): "Wrong PIN. N attempts left.", then the countdown.
    let fixture = locked(Secret::Pin, PIN, None, false);
    let app = &fixture.app;
    for left in (1..=4).rev() {
        let wrong = login(app, "000000").await;
        assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
        let body: Value = serde_json::from_str(&wrong.text).unwrap();
        assert_eq!(body["attemptsLeft"], left, "{body}");
        assert!(body.get("retryAfter").is_none(), "{body}");
    }
    let fifth: Value = serde_json::from_str(&login(app, "000000").await.text).unwrap();
    assert_eq!(fifth["attemptsLeft"], 0);
    assert_eq!(fifth["retryAfter"], 30, "the first lockout: {fifth}");
}

#[tokio::test]
async fn password_failures_lock_out_that_client_only() {
    let fixture = locked(Secret::Password, PASSWORD, None, false);
    let app = &fixture.app;
    let stranger = [203, 0, 113, 7];
    for _ in 0..5 {
        let answer = call(app, login_from("guess guess", stranger)).await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
    }
    let answer = call(app, login_from(PASSWORD, stranger)).await;
    assert_eq!(answer.status, StatusCode::TOO_MANY_REQUESTS);
    let owner = call(app, login_from(PASSWORD, [198, 51, 100, 2])).await;
    assert_eq!(owner.status, StatusCode::OK);
}

#[tokio::test]
async fn the_host_guard_stays_for_a_pin_and_goes_for_a_password() {
    let pin = locked(Secret::Pin, PIN, None, false);
    let password = locked(Secret::Password, PASSWORD, None, true);
    let from = |host: &str| {
        Request::get("/login")
            .header(header::HOST, host)
            .body(Body::empty())
            .unwrap()
    };
    // A rebound DNS name cannot even reach the PIN prompt (no lockout from another site).
    assert_eq!(
        call(&pin.app, from("evil.example:8788")).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&pin.app, from("127.0.0.1:8788")).await.status,
        StatusCode::OK
    );
    // A password instance is meant to be reached by name.
    assert_eq!(
        call(&password.app, from("notes.example.org")).await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn a_network_bound_instance_has_no_remote_servers() {
    // RS2 (ADR-025 § 5): a server reached over the network never relays to other servers.
    let fixture = locked(Secret::Password, PASSWORD, None, true);
    let cookie = session_cookie(&login(&fixture.app, PASSWORD).await);
    for (method, uri, body) in every_route() {
        if !uri.starts_with("/api/remotes") {
            continue;
        }
        let answer = call(&fixture.app, request(&method, uri, body, Some(&cookie))).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{method} {uri}");
    }
}

#[tokio::test]
async fn the_bearer_token_still_opens_a_locked_core() {
    let fixture = locked(Secret::Password, PASSWORD, Some("node-token"), false);
    let notes = Request::get("/core/v1/vaults/default/notes")
        .header(header::AUTHORIZATION, "Bearer node-token")
        .body(Body::empty())
        .unwrap();
    assert_eq!(call(&fixture.app, notes).await.status, StatusCode::OK);
    let wrong = Request::get("/core/v1/vaults/default/notes")
        .header(header::AUTHORIZATION, "Bearer other")
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        call(&fixture.app, wrong).await.status,
        StatusCode::UNAUTHORIZED
    );
}

/// A solo instance whose vaults come from `fluffmind.toml`, as `fluffmind serve` without
/// `--vault` runs it; `lock` adds a PIN.
fn editable(lock: bool, allow_open: bool) -> (tempfile::TempDir, Router) {
    let root = tempfile::tempdir().unwrap();
    let vault = root.path().join("vaults/handbook");
    let data = root.path().join("data");
    std::fs::create_dir_all(&vault).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    let pin = Lock::new(Secret::Pin, PIN).unwrap();
    let auth = if lock {
        format!("[auth]\nmode = \"pin\"\nhash = \"{}\"\n\n", pin.hash)
    } else {
        String::new()
    };
    let toml = format!(
        "{auth}[[vaults]]\nid = \"handbook\"\npath = {:?}\n",
        vault.display().to_string()
    );
    std::fs::write(data.join("fluffmind.toml"), toml).unwrap();
    let app = router(Config {
        vaults: vec![VaultEntry {
            id: "handbook".into(),
            path: vault,
            ..Default::default()
        }],
        lock: lock.then_some(pin),
        allow_open,
        data_dir: Some(data),
        editable_vaults: true,
        ..Default::default()
    })
    .unwrap();
    (root, app)
}

#[tokio::test]
async fn the_solo_owner_adds_a_vault() {
    // UI-8 onboarding: the owner (a session) adds a folder; it is created and served at once.
    let (root, app) = editable(true, false);
    let folder = root.path().join("vaults/research");
    let body = json!({ "path": folder.display().to_string(), "name": "Research", "git": "commit" });
    let refused = call(
        &app,
        request(
            &Method::PUT,
            "/api/admin/vaults/research",
            Some(body.clone()),
            None,
        ),
    )
    .await;
    assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
    assert!(!folder.exists());

    let cookie = session_cookie(&login(&app, PIN).await);
    let added = call(
        &app,
        request(
            &Method::PUT,
            "/api/admin/vaults/research",
            Some(body),
            Some(&cookie),
        ),
    )
    .await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);
    assert!(folder.is_dir());
    let vaults: Value = serde_json::from_str(
        &call(
            &app,
            request(&Method::GET, "/api/vaults", None, Some(&cookie)),
        )
        .await
        .text,
    )
    .unwrap();
    assert_eq!(
        vaults,
        json!([
            { "id": "handbook", "name": "handbook", "role": "owner", "templates": "templates" },
            { "id": "research", "name": "Research", "role": "owner", "templates": "templates" },
        ])
    );
    let toml = std::fs::read_to_string(root.path().join("data/fluffmind.toml")).unwrap();
    assert!(
        toml.contains("[auth]") && toml.contains("name = \"Research\""),
        "{toml}"
    );
}

/// PRD-049 § 6: the solo owner sets a vault's templates folder as on the admin route.
#[tokio::test]
async fn the_solo_owner_sets_the_templates_folder() {
    let (root, app) = editable(true, false);
    let body = json!({ "templates": "meta/templates" });
    let put = |cookie: Option<&str>| {
        request(
            &Method::PUT,
            "/api/vaults/handbook/templates",
            Some(body.clone()),
            cookie,
        )
    };
    assert_eq!(call(&app, put(None)).await.status, StatusCode::UNAUTHORIZED);
    let cookie = session_cookie(&login(&app, PIN).await);
    let answer = call(&app, put(Some(&cookie))).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    let toml = std::fs::read_to_string(root.path().join("data/fluffmind.toml")).unwrap();
    assert!(
        toml.contains("[auth]") && toml.contains("templates = \"meta/templates\""),
        "{toml}"
    );
    let vaults = call(
        &app,
        request(&Method::GET, "/api/vaults", None, Some(&cookie)),
    )
    .await;
    assert_eq!(json_of(&vaults)[0]["templates"], "meta/templates");
}

#[tokio::test]
async fn an_open_instance_edits_vaults_on_loopback_only() {
    let (root, app) = editable(false, false);
    let body = |name: &str| {
        Some(json!({ "path": root.path().join("vaults").join(name).display().to_string() }))
    };
    let local = call(
        &app,
        request(&Method::PUT, "/api/admin/vaults/a", body("a"), None),
    )
    .await;
    assert_eq!(local.status, StatusCode::CREATED, "{}", local.text);

    // FLUFFMIND_ALLOW_OPEN=1: anyone on the network is "the owner"; no folders for them.
    let (root, app) = editable(false, true);
    for (method, uri, body) in [
        (Method::GET, "/api/admin/vaults", None),
        (
            Method::PUT,
            "/api/admin/vaults/b",
            Some(json!({ "path": root.path().join("vaults/b").display().to_string() })),
        ),
        (Method::DELETE, "/api/admin/vaults/handbook", None),
    ] {
        let answer = call(&app, request(&method, uri, body, None)).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    assert!(!root.path().join("vaults/b").exists());
}

fn put_lock(body: Value, cookie: Option<&str>) -> Request<Body> {
    let mut request = request(&Method::PUT, "/api/lock", Some(body), cookie);
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 50000))));
    request
}

fn json_of(answer: &Answer) -> Value {
    serde_json::from_str(&answer.text).unwrap_or(Value::Null)
}

/// UI-9, Settings → Security: the owner changes the lock with the current secret, through
/// the login limiter; it applies at once and ends the other sessions.
#[tokio::test]
async fn the_owner_changes_the_lock_with_the_current_secret() {
    let fixture = locked(Secret::Pin, PIN, None, false);
    let app = &fixture.app;
    let mine = session_cookie(&login(app, PIN).await);
    let other = session_cookie(&login(app, PIN).await);
    let new_pin = json!({ "mode": "pin", "secret": "13579135" });

    let missing = call(app, put_lock(new_pin.clone(), Some(&mine))).await;
    assert_eq!(missing.status, StatusCode::BAD_REQUEST, "{}", missing.text);
    let mut wrong = new_pin.clone();
    wrong["current"] = json!("000000");
    let refused = call(app, put_lock(wrong, Some(&mine))).await;
    assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
    assert_eq!(json_of(&refused)["attemptsLeft"], 4);
    // The same counter as the lock page's.
    assert_eq!(
        json_of(&login(app, "000000").await)["attemptsLeft"],
        3,
        "shared with /login"
    );
    for (body, why) in [
        (
            json!({ "mode": "pin", "secret": "12345", "current": PIN }),
            "short",
        ),
        (
            json!({ "mode": "none", "secret": "x", "current": PIN }),
            "no lock: CLI only",
        ),
    ] {
        let answer = call(app, put_lock(body, Some(&mine))).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{why}");
    }

    let mut right = new_pin.clone();
    right["current"] = json!(PIN);
    let changed = call(app, put_lock(right, Some(&mine))).await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.text);
    let fresh = session_cookie(&changed);
    let notes = |cookie: &str| request(&Method::GET, "/api/notes", None, Some(cookie));
    for (cookie, status) in [
        (&other, StatusCode::UNAUTHORIZED),
        (&mine, StatusCode::UNAUTHORIZED),
        (&fresh, StatusCode::OK),
    ] {
        assert_eq!(call(app, notes(cookie)).await.status, status, "{cookie}");
    }
    let toml = std::fs::read_to_string(fixture.data.path().join("fluffmind.toml")).unwrap();
    assert!(toml.contains("pin_length = 8"), "{toml}");
    let page = call(app, request(&Method::GET, "/login", None, None)).await;
    assert!(page.text.contains("PIN digit 8 of 8"), "{}", page.text);
    assert!(
        !page.text.contains("maxlength=\"1\""),
        "autofill lands whole"
    );
    assert_eq!(page.headers[header::REFERRER_POLICY], "no-referrer");
    assert_eq!(login(app, PIN).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(login(app, "13579135").await.status, StatusCode::OK);
    let session: Value = json_of(
        &call(
            app,
            request(&Method::GET, "/api/session", None, Some(&fresh)),
        )
        .await,
    );
    assert_eq!(session["pinLength"], 8, "{session}");
    assert_eq!(session["loopback"], true);
    assert_eq!(session["lockEditable"], true);

    // From a PIN to a password, at once (no restart).
    let password = json!({ "mode": "password", "secret": PASSWORD, "current": "13579135" });
    let switched = call(app, put_lock(password, Some(&fresh))).await;
    assert_eq!(switched.status, StatusCode::OK, "{}", switched.text);
    let page = call(app, request(&Method::GET, "/login", None, None)).await;
    assert!(page.text.contains("Master password"), "{}", page.text);
    assert_eq!(login(app, PASSWORD).await.status, StatusCode::OK);
}

#[tokio::test]
async fn a_pin_set_from_the_ui_needs_a_loopback_bind() {
    let fixture = locked(Secret::Password, PASSWORD, None, true);
    let cookie = session_cookie(&login(&fixture.app, PASSWORD).await);
    let body = json!({ "mode": "pin", "secret": "123456", "current": PASSWORD });
    let answer = call(&fixture.app, put_lock(body, Some(&cookie))).await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    assert!(answer.text.contains("loopback"), "{}", answer.text);
    assert_eq!(login(&fixture.app, PASSWORD).await.status, StatusCode::OK);
}

#[tokio::test]
async fn a_lock_set_from_the_command_line_while_open_needs_its_secret() {
    let (root, app) = editable(false, false);
    // `set-pin` runs while the instance serves with no lock.
    let cli = Lock::new(Secret::Pin, PIN).unwrap();
    fluffmind_server::config::save_lock(&root.path().join("data"), &cli)
        .await
        .unwrap();
    let set = call(
        &app,
        put_lock(json!({ "mode": "pin", "secret": "654321" }), None),
    )
    .await;
    assert_eq!(set.status, StatusCode::BAD_REQUEST, "{}", set.text);
    assert!(set.text.contains("current"), "{}", set.text);
}

#[tokio::test]
async fn an_open_instance_gets_its_first_lock_at_once() {
    let (root, app) = editable(false, false);
    let vaults = |cookie: Option<&str>| request(&Method::GET, "/api/vaults", None, cookie);
    assert_eq!(call(&app, vaults(None)).await.status, StatusCode::OK);
    let session = json_of(&call(&app, request(&Method::GET, "/api/session", None, None)).await);
    assert_eq!(session["mode"], "none");
    assert_eq!(session["lockEditable"], true);
    assert!(session.get("pinLength").is_none());
    // Nothing to unlock yet: the lock page sends to the app.
    let page = call(&app, request(&Method::GET, "/login", None, None)).await;
    assert_eq!(page.status, StatusCode::SEE_OTHER);

    // A first lock takes no current secret.
    let set = call(
        &app,
        put_lock(json!({ "mode": "pin", "secret": PIN }), None),
    )
    .await;
    assert_eq!(set.status, StatusCode::OK, "{}", set.text);
    let cookie = session_cookie(&set);
    assert_eq!(
        call(&app, vaults(None)).await.status,
        StatusCode::UNAUTHORIZED
    );
    let page = call(&app, request(&Method::GET, "/notes/x", None, None)).await;
    assert!(page.text.contains("PIN digit 1 of 6"), "{}", page.text);
    assert_eq!(
        call(&app, vaults(Some(&cookie))).await.status,
        StatusCode::OK
    );
    let toml = std::fs::read_to_string(root.path().join("data/fluffmind.toml")).unwrap();
    assert!(
        toml.contains("mode = \"pin\"") && toml.contains("[[vaults]]"),
        "{toml}"
    );
    // Now it takes the current one, and the session of the first lock is the caller's.
    let again = call(
        &app,
        put_lock(json!({ "mode": "pin", "secret": "654321" }), Some(&cookie)),
    )
    .await;
    assert_eq!(again.status, StatusCode::BAD_REQUEST);
    assert_eq!(login(&app, PIN).await.status, StatusCode::OK);
}

#[tokio::test]
async fn an_open_instance_off_loopback_cannot_be_locked_from_the_network() {
    let (_root, app) = editable(false, true);
    let answer = call(
        &app,
        put_lock(json!({ "mode": "password", "secret": PASSWORD }), None),
    )
    .await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);
    let session = json_of(&call(&app, request(&Method::GET, "/api/session", None, None)).await);
    assert_eq!(session["lockEditable"], false);
    assert_eq!(
        call(&app, request(&Method::GET, "/api/vaults", None, None))
            .await
            .status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn a_lock_needs_a_data_dir() {
    let vault = tempfile::tempdir().unwrap();
    let error = router(Config {
        vaults: vec![VaultEntry {
            id: "default".into(),
            path: vault.path().to_path_buf(),
            ..Default::default()
        }],
        lock: Some(Lock {
            secret: Secret::Pin,
            hash: hash_secret(PIN).unwrap(),
            pin_length: None,
        }),
        ..Default::default()
    })
    .err()
    .unwrap();
    assert!(error.contains("data dir"), "{error}");
}

// --- Device credentials (RS1, ADR-025 § 3) ---------------------------------------------------

/// A device login from loopback: `{ secret, device }`.
fn device_login(value: &str, device: Value) -> Request<Body> {
    let body = json!({ "secret": value, "device": device });
    let mut request = request(&Method::POST, "/login", Some(body), None);
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 50000))));
    request
}

/// The `fm_device_…` token of a device login named `name`.
async fn device_token(app: &Router, value: &str, name: &str) -> String {
    let answer = call(app, device_login(value, json!(name))).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    json_of(&answer)["token"].as_str().unwrap().to_string()
}

/// A request sent with `Authorization: Bearer <token>` and no cookie.
fn bearer(method: &Method, uri: &str, body: Option<Value>, token: &str) -> Request<Body> {
    let mut request = request(method, uri, body, None);
    request.headers_mut().insert(
        header::AUTHORIZATION,
        format!("Bearer {token}").parse().unwrap(),
    );
    request
}

async fn device_status(app: &Router, token: &str) -> StatusCode {
    call(app, bearer(&Method::GET, "/api/notes", None, token))
        .await
        .status
}

/// The routes a device credential opens (ADR-025 § 3), written out apart from the gate's
/// `device_route` so that a change there shows here.
fn device_allowed(uri: &str) -> bool {
    let path = uri.split('?').next().unwrap();
    [
        "/api/notes",
        "/api/folders",
        "/api/attachments",
        "/api/pages",
        "/api/history",
        "/api/trash",
    ]
    .iter()
    .any(|p| path == *p || path.starts_with(&format!("{p}/")))
        || matches!(
            path,
            "/api/graph"
                | "/api/search"
                | "/api/daily-template"
                | "/api/sync-status"
                | "/api/sync/snapshot"
                | "/api/events"
                | "/api/vaults"
                | "/api/session"
                | "/api/vaults/default/prefs/pins"
                | "/api/vaults/default/templates/files"
                | "/api/vaults/default/templates/files/templates/a.md"
                | "/logout"
        )
}

/// Reads SSE `data:` lines until `count` arrived or `wait` ran out; `None` once it ended.
async fn next_events(
    body: &mut Body,
    count: usize,
    wait: std::time::Duration,
) -> Option<Vec<Value>> {
    let mut events = Vec::new();
    let deadline = tokio::time::Instant::now() + wait;
    while events.len() < count {
        match tokio::time::timeout_at(deadline, body.frame()).await {
            Ok(Some(Ok(frame))) => {
                let Ok(bytes) = frame.into_data() else {
                    continue;
                };
                for line in String::from_utf8_lossy(&bytes).lines() {
                    if let Some(data) = line.strip_prefix("data:") {
                        events.push(serde_json::from_str(data.trim()).unwrap());
                    }
                }
            }
            Ok(None) | Ok(Some(Err(_))) => return None,
            Err(_) => break,
        }
    }
    Some(events)
}

/// The UI event stream of a device credential, open and delivering.
async fn device_stream(app: &Router, token: &str) -> Body {
    let open = bearer(&Method::GET, "/api/events", None, token);
    let response = app.clone().oneshot(open).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    response.into_body()
}

const TICK: std::time::Duration = std::time::Duration::from_secs(2);

#[tokio::test]
async fn a_device_login_answers_a_bearer_and_no_cookie() {
    for (secret, value) in [(Secret::Password, PASSWORD), (Secret::Pin, PIN)] {
        let fixture = locked(secret, value, None, false);
        let app = &fixture.app;
        let health = json_of(&call(app, request(&Method::GET, "/health", None, None)).await);
        assert_eq!(
            health,
            json!({ "ok": true, "app": "fluffmind", "api": 2, "signIn": secret.name(), "relink": true, "attachmentWrites": true, "history": true, "agentApi": 3 })
        );
        let answer = call(app, device_login(value, json!("Laptop"))).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
        assert!(answer.headers.get(header::SET_COOKIE).is_none());
        let body = json_of(&answer);
        assert_eq!(body["api"], 2);
        assert_eq!(body["version"], env!("CARGO_PKG_VERSION"));
        let token = body["token"].as_str().unwrap();
        assert!(token.starts_with("fm_device_"), "{token}");
        assert_eq!(device_status(app, token).await, StatusCode::OK);
        // Never as the session cookie.
        let cookie = format!("fm_session={token}");
        let as_cookie = call(
            app,
            request(&Method::GET, "/api/notes", None, Some(&cookie)),
        )
        .await;
        assert_eq!(as_cookie.status, StatusCode::UNAUTHORIZED);
        // A bad name is refused before the secret is checked.
        for name in [json!(""), json!("x".repeat(101)), json!(5), json!("a\nb")] {
            let bad = call(app, device_login(value, name.clone())).await;
            assert_eq!(bad.status, StatusCode::BAD_REQUEST, "{name}");
        }
    }
}

#[tokio::test]
async fn a_device_credential_opens_the_ui_vault_routes_only() {
    let fixture = locked(Secret::Password, PASSWORD, Some("core-token"), false);
    let app = &fixture.app;
    let token = device_token(app, PASSWORD, "Laptop").await;
    for (method, uri, body) in every_route() {
        if uri == "/logout" || uri.ends_with("events") {
            continue; // ends the credential / never ends
        }
        let answer = call(app, bearer(&method, uri, body, &token)).await;
        if device_allowed(uri) {
            assert!(
                answer.status != StatusCode::UNAUTHORIZED && answer.status != StatusCode::FORBIDDEN,
                "{method} {uri}: {} {}",
                answer.status,
                answer.text
            );
        } else {
            assert_eq!(
                answer.status,
                StatusCode::FORBIDDEN,
                "{method} {uri}: {}",
                answer.text
            );
            assert!(!answer.text.contains("the app"), "{method} {uri}");
        }
    }
    for uri in [
        "/api/notes",
        "/api/graph",
        "/api/vaults",
        "/api/session",
        "/api/vaults/default/prefs/pins",
        "/api/vaults/default/templates/files",
    ] {
        let answer = call(app, bearer(&Method::GET, uri, None, &token)).await;
        assert_eq!(answer.status, StatusCode::OK, "{uri}: {}", answer.text);
    }
    // Neither the core's bearer nor an agent token is a device credential, and a forged one
    // opens nothing.
    for other in ["fm_agent_0000", "fm_device_forged"] {
        assert_eq!(device_status(app, other).await, StatusCode::UNAUTHORIZED);
    }
    let core = call(
        app,
        bearer(&Method::GET, "/api/admin/vaults", None, "core-token"),
    )
    .await;
    assert_eq!(
        core.status,
        StatusCode::OK,
        "the core's bearer is unchanged"
    );
}

/// Card A10 (ADR-034 § 6): a device credential reaches the agent routes of a vault named with
/// `?vault=` while its agent access is on, as the solo owner; never MCP or the token routes.
#[tokio::test]
async fn a_device_credential_reaches_the_agent_routes_of_a_vault_with_agent_access_on() {
    let fixture = locked(Secret::Password, PASSWORD, None, false);
    let app = &fixture.app;
    let token = device_token(app, PASSWORD, "Laptop").await;
    let read = "/api/agent/notes/secret?vault=default";
    let off = call(app, bearer(&Method::GET, read, None, &token)).await;
    assert_eq!(off.status, StatusCode::FORBIDDEN, "{}", off.text);
    assert_eq!(json_of(&off)["reason"], "agent-off");
    fluffmind_server::auth::Store::open(fixture.data.path())
        .unwrap()
        .set_agent_enabled("default", true)
        .unwrap();
    let on = call(app, bearer(&Method::GET, read, None, &token)).await;
    assert_eq!(on.status, StatusCode::OK, "{}", on.text);
    let hash = json_of(&on)["contentHash"].as_str().unwrap().to_string();
    let mut stream = device_stream(app, &token).await;
    let body = json!({ "content": "# Secret note\n\nBy an agent.\n", "expectedContentHash": hash });
    let write = bearer(&Method::PUT, read, Some(body), &token);
    assert_eq!(call(app, write).await.status, StatusCode::OK);
    assert_eq!(
        std::fs::read_to_string(fixture.vault.path().join("secret.md")).unwrap(),
        "# Secret note\n\nBy an agent.\n"
    );
    // The app's live update says an agent made it.
    let events = next_events(&mut stream, 1, TICK).await.unwrap();
    assert_eq!(events[0]["noteId"], "secret", "{events:?}");
    assert_eq!(events[0]["agent"], true, "{events:?}");
    for (method, uri) in [
        // No vault, an unknown one, MCP, the owner's token routes: refused.
        (Method::GET, "/api/agent/workspace"),
        (Method::GET, "/api/agent/workspace?vault=other"),
        (Method::POST, "/api/mcp?vault=default"),
        (Method::GET, "/api/vaults/default/agent"),
        (Method::PATCH, "/api/vaults/default/agent"),
        (Method::POST, "/api/vaults/default/agent/tokens"),
        (Method::GET, "/api/agent/vaults"),
    ] {
        let body = (method != Method::GET)
            .then(|| json!({ "name": "x", "scope": "write", "agentEnabled": false }));
        let answer = call(app, bearer(&method, uri, body, &token)).await;
        assert_eq!(
            answer.status,
            StatusCode::FORBIDDEN,
            "{method} {uri}: {}",
            answer.text
        );
    }
    // A device never revokes an agent token, and never turned agent access off above.
    let store = fluffmind_server::auth::Store::open(fixture.data.path()).unwrap();
    let (row, _) = store
        .create_agent_token(
            "default",
            "cursor",
            fluffmind_server::team::Role::Read,
            None,
        )
        .unwrap();
    let uri = format!(
        "/api/vaults/default/agent/tokens/{}",
        row["id"].as_str().unwrap()
    );
    let answer = call(app, bearer(&Method::DELETE, &uri, Some(json!({})), &token)).await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN, "{}", answer.text);
    let tokens = store.agent_tokens(Some("default")).unwrap();
    assert!(
        tokens.iter().all(|t| t["revokedAt"].is_null()),
        "{tokens:?}"
    );
    assert!(store.agent_enabled("default").unwrap());
    // Revoked: a 401 (the relaying app reads `signed-out`).
    let logout = bearer(&Method::POST, "/logout", Some(json!({})), &token);
    call(app, logout).await;
    let gone = call(app, bearer(&Method::GET, read, None, &token)).await;
    assert_eq!(gone.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn failed_device_logins_lock_the_browser_login_out() {
    let fixture = locked(Secret::Pin, PIN, None, false);
    let app = &fixture.app;
    for left in (0..=4).rev() {
        let wrong = call(app, device_login("000000", json!("Laptop"))).await;
        assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
        assert_eq!(json_of(&wrong)["attemptsLeft"], left);
    }
    let browser = login(app, PIN).await;
    assert_eq!(browser.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(json_of(&browser)["retryAfter"].as_u64().is_some());
    let device = call(app, device_login(PIN, json!("Laptop"))).await;
    assert_eq!(device.status, StatusCode::TOO_MANY_REQUESTS);
}

/// Every solo revoke path ends device credentials and their open event streams.
#[tokio::test]
async fn every_solo_revoke_ends_device_credentials_and_their_streams() {
    let fixture = locked(Secret::Pin, PIN, None, false);
    let app = &fixture.app;
    let cookie = session_cookie(&login(app, PIN).await);

    // `POST /logout` with the bearer: that credential only, no cookie touched.
    let a = device_token(app, PIN, "A").await;
    let b = device_token(app, PIN, "B").await;
    let mut stream = device_stream(app, &a).await;
    let write = request(
        &Method::PUT,
        "/api/notes/live",
        Some(json!({ "content": "# live" })),
        Some(&cookie),
    );
    assert!(call(app, write).await.status.is_success());
    let events = next_events(&mut stream, 1, TICK).await.unwrap();
    assert_eq!(
        events[0]["noteId"], "live",
        "the stream delivers until revoked"
    );
    let out = call(app, bearer(&Method::POST, "/logout", None, &a)).await;
    assert_eq!(out.status, StatusCode::OK);
    assert!(out.headers.get(header::SET_COOKIE).is_none());
    assert_eq!(device_status(app, &a).await, StatusCode::UNAUTHORIZED);
    assert_eq!(next_events(&mut stream, 1, TICK).await, None);
    assert_eq!(device_status(app, &b).await, StatusCode::OK);
    let notes = request(&Method::GET, "/api/notes", None, Some(&cookie));
    assert_eq!(call(app, notes).await.status, StatusCode::OK);

    // `DELETE /api/devices/{id}` from Settings → Security (Q6).
    let list = call(
        app,
        request(&Method::GET, "/api/devices", None, Some(&cookie)),
    )
    .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    let list = json_of(&list);
    assert_eq!(list.as_array().unwrap().len(), 1, "{list}");
    assert_eq!(list[0]["label"], "B");
    assert!(list[0]["lastSeenAt"].as_str().unwrap().ends_with('Z'));
    let id = list[0]["id"].as_str().unwrap().to_string();
    assert!(!list.to_string().contains(&b), "no token in the list");
    let mut stream = device_stream(app, &b).await;
    let end = |cookie: &str| {
        request(
            &Method::DELETE,
            &format!("/api/devices/{id}"),
            None,
            Some(cookie),
        )
    };
    assert_eq!(call(app, end(&cookie)).await.status, StatusCode::OK);
    assert_eq!(device_status(app, &b).await, StatusCode::UNAUTHORIZED);
    assert_eq!(next_events(&mut stream, 1, TICK).await, None);
    assert_eq!(call(app, end(&cookie)).await.status, StatusCode::NOT_FOUND);

    // `PUT /api/lock`.
    let c = device_token(app, PIN, "C").await;
    let mut stream = device_stream(app, &c).await;
    let body = json!({ "mode": "pin", "secret": "135790", "current": PIN });
    assert_eq!(
        call(app, put_lock(body, Some(&cookie))).await.status,
        StatusCode::OK
    );
    assert_eq!(device_status(app, &c).await, StatusCode::UNAUTHORIZED);
    assert_eq!(next_events(&mut stream, 1, TICK).await, None);

    // `fluffmind set-pin` on the machine, while the server runs.
    let d = device_token(app, "135790", "D").await;
    let mut stream = device_stream(app, &d).await;
    let mut cli = std::process::Command::new(env!("CARGO_BIN_EXE_fluffmind"))
        .arg("set-pin")
        .arg("--data-dir")
        .arg(fixture.data.path())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    use std::io::Write;
    cli.stdin.take().unwrap().write_all(b"246802\n").unwrap();
    assert!(cli.wait().unwrap().success());
    assert_eq!(device_status(app, &d).await, StatusCode::UNAUTHORIZED);
    assert_eq!(next_events(&mut stream, 1, TICK).await, None);
}

fn git_in(dir: &std::path::Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// PRD-053: every kind of write is committed as the owner, with the path it came through, and a
/// run tells the UI.
#[tokio::test]
async fn each_write_path_is_committed_with_its_trailer() {
    let vault = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let dir = vault.path();
    git_in(dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("secret.md"), "# Secret note\n").unwrap();
    git_in(dir, &["add", "-A"]);
    git_in(dir, &["commit", "-q", "-m", "first"]);
    let lock = Lock::new(Secret::Password, PASSWORD).unwrap();
    let toml = format!("[auth]\nmode = \"password\"\nhash = \"{}\"\n", lock.hash);
    std::fs::write(data.path().join("fluffmind.toml"), toml).unwrap();
    let app = router(Config {
        vaults: vec![VaultEntry {
            id: "default".into(),
            path: dir.to_path_buf(),
            git: fluffmind_server::snapshot::GitMode::Commit,
            ..Default::default()
        }],
        git: fluffmind_server::snapshot::find_git(),
        snapshot_idle: std::time::Duration::from_secs(60),
        manual_gap: Some(std::time::Duration::ZERO),
        token: Some("core-token".into()),
        lock: Some(lock),
        data_dir: Some(data.path().to_path_buf()),
        ..Default::default()
    })
    .unwrap();
    let cookie = session_cookie(&login(&app, PASSWORD).await);
    let device = device_token(&app, PASSWORD, "Laptop").await;
    let store = fluffmind_server::auth::Store::open(data.path()).unwrap();
    store.set_agent_enabled("default", true).unwrap();
    let role = fluffmind_server::team::Role::Write;
    let (_, agent) = store
        .create_agent_token("default", "cursor", role, None)
        .unwrap();

    let post = Method::POST;
    let note = |id: &str| Some(json!({ "id": id, "content": "text" }));
    let writes = [
        (
            request(&post, "/api/notes", note("web"), Some(&cookie)),
            "Create web.md",
            "web",
        ),
        (
            bearer(&post, "/api/notes", note("dev"), &device),
            "Create dev.md",
            "device Laptop",
        ),
        (
            bearer(&post, "/api/agent/notes", note("bot"), &agent),
            "Create bot.md",
            "agent cursor",
        ),
        (
            bearer(
                &Method::PUT,
                "/core/v1/vaults/default/notes/core",
                note("core"),
                "core-token",
            ),
            "Create core.md",
            "web",
        ),
        (
            request(
                &Method::PATCH,
                "/api/notes/web",
                Some(json!({ "newId": "moved" })),
                Some(&cookie),
            ),
            "Move web.md → moved.md",
            "web",
        ),
    ];
    let mut stream = device_stream(&app, &device).await;
    for (write, subject, via) in writes {
        let answer = call(&app, write).await;
        assert!(answer.status.is_success(), "{subject}: {}", answer.text);
        let body = Some(json!({}));
        let run = request(&post, "/api/sync/snapshot", body, Some(&cookie));
        let run = call(&app, run).await;
        let status = &json_of(&run)["snapshot"]["status"];
        assert_eq!(status, "clean", "{}", run.text);
        let commit = git_in(dir, &["log", "-1", "--format=%s%n%ae%n%B"]);
        assert!(commit.starts_with(subject), "{commit}");
        let trailer = format!("Fluffmind-Via: {via}\n");
        assert!(commit.contains(&trailer), "{commit}");
        assert!(
            commit.contains("@users.noreply.fluffmind.invalid"),
            "{commit}"
        );
    }
    let events = next_events(&mut stream, 40, TICK).await.unwrap();
    assert!(
        events.iter().any(|e| e["reason"] == "snapshot"),
        "{events:?}"
    );
}

/// PRD-053 snap-3: a second "Snapshot now" within the gap is a 429 with `retryAfter`.
#[tokio::test]
async fn a_second_snapshot_now_within_the_gap_is_a_429() {
    let vault = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let dir = vault.path();
    git_in(dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("a.md"), "# A\n").unwrap();
    let lock = Lock::new(Secret::Password, PASSWORD).unwrap();
    let toml = format!("[auth]\nmode = \"password\"\nhash = \"{}\"\n", lock.hash);
    std::fs::write(data.path().join("fluffmind.toml"), toml).unwrap();
    let app = router(Config {
        vaults: vec![VaultEntry {
            id: "default".into(),
            path: dir.to_path_buf(),
            git: fluffmind_server::snapshot::GitMode::Commit,
            ..Default::default()
        }],
        git: fluffmind_server::snapshot::find_git(),
        lock: Some(lock),
        data_dir: Some(data.path().to_path_buf()),
        ..Default::default()
    })
    .unwrap();
    let cookie = session_cookie(&login(&app, PASSWORD).await);
    let post = Method::POST;
    let snap = || request(&post, "/api/sync/snapshot", Some(json!({})), Some(&cookie));
    let first = call(&app, snap()).await;
    assert!(first.status.is_success(), "{}", first.text);
    let second = call(&app, snap()).await;
    assert_eq!(second.status.as_u16(), 429, "{}", second.text);
    assert!(json_of(&second)["retryAfter"].as_u64().unwrap() >= 1);
}
