//! Per-user preferences in the solo modes (PLAN-043 R5c): one implicit local user owns the
//! pins, whatever unlocks the instance. Team mode is in `team_mode.rs`, forward-auth in
//! `forward_auth.rs`.

use std::net::SocketAddr;
use std::path::Path;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use fluffmind_server::auth::{Lock, Secret};
use fluffmind_server::config::VaultEntry;
use fluffmind_server::server::{router, Config};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

const PINS: &str = "/api/vaults/default/prefs/pins";

fn app(vault: &Path, data: Option<&Path>, lock: Option<Lock>) -> Router {
    router(Config {
        vaults: vec![VaultEntry {
            id: "default".into(),
            path: vault.to_path_buf(),
            ..Default::default()
        }],
        data_dir: data.map(Path::to_path_buf),
        lock,
        ..Default::default()
    })
    .unwrap()
}

async fn call(
    app: &Router,
    method: Method,
    uri: &str,
    body: Option<Value>,
    cookie: Option<&str>,
) -> (StatusCode, Value, axum::http::HeaderMap) {
    let mut builder = Request::builder().method(method.clone()).uri(uri);
    if method != Method::GET {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    if let Some(cookie) = cookie {
        builder = builder.header(header::COOKIE, cookie);
    }
    let mut request = builder
        .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
        .unwrap();
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 50000))));
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        headers,
    )
}

fn vault() -> tempfile::TempDir {
    let vault = tempfile::tempdir().unwrap();
    std::fs::write(vault.path().join("one.md"), "# One\n").unwrap();
    std::fs::write(vault.path().join("two.md"), "# Two\n").unwrap();
    vault
}

#[tokio::test]
async fn the_local_owner_keeps_pins_across_restarts_and_a_new_lock() {
    let vault = vault();
    let data = tempfile::tempdir().unwrap();
    let open = app(vault.path(), Some(data.path()), None);
    let (status, body, _) = call(&open, Method::GET, PINS, None, None).await;
    assert_eq!((status, body), (StatusCode::OK, json!({ "pins": [] })));
    let pins = Some(json!({ "pins": ["two", "one"] }));
    let (status, body, _) = call(&open, Method::PUT, PINS, pins, None).await;
    assert_eq!(
        (status, body),
        (StatusCode::OK, json!({ "pins": ["two", "one"] }))
    );
    let (status, _, _) = call(
        &open,
        Method::GET,
        "/api/vaults/nope/prefs/pins",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // A restart keeps them.
    let open = app(vault.path(), Some(data.path()), None);
    let (_, body, _) = call(&open, Method::GET, PINS, None, None).await;
    assert_eq!(body, json!({ "pins": ["two", "one"] }));

    // So does a PIN set later: the same owner, now behind the lock.
    let lock = Lock::new(Secret::Pin, "424242").unwrap();
    let toml = format!("[auth]\nmode = \"pin\"\nhash = \"{}\"\n", lock.hash);
    std::fs::write(data.path().join("fluffmind.toml"), toml).unwrap();
    let locked = app(vault.path(), Some(data.path()), Some(lock));
    let (status, _, _) = call(&locked, Method::GET, PINS, None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let login = Some(json!({ "secret": "424242" }));
    let (status, _, headers) = call(&locked, Method::POST, "/login", login, None).await;
    assert_eq!(status, StatusCode::OK);
    let cookie = headers[header::SET_COOKIE].to_str().unwrap();
    let cookie = cookie.split(';').next().unwrap();
    let (_, body, _) = call(&locked, Method::GET, PINS, None, Some(cookie)).await;
    assert_eq!(body, json!({ "pins": ["two", "one"] }));

    // The UI's rename moves the pin.
    let moved = Some(json!({ "newId": "deux" }));
    let (status, _, _) = call(
        &locked,
        Method::PATCH,
        "/api/notes/two",
        moved,
        Some(cookie),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, body, _) = call(&locked, Method::GET, PINS, None, Some(cookie)).await;
    assert_eq!(body, json!({ "pins": ["deux", "one"] }));
}

#[tokio::test]
async fn without_a_data_dir_there_is_no_store() {
    let vault = vault();
    let app = app(vault.path(), None, None);
    let (status, _, _) = call(&app, Method::GET, PINS, None, None).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    // The rest of the API does not depend on it.
    let (status, _, _) = call(
        &app,
        Method::DELETE,
        "/api/notes/one",
        Some(json!({})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // An open instance whose data dir cannot hold fluffmind.db still starts, pins off.
    let blocked = tempfile::tempdir().unwrap();
    let not_a_dir = blocked.path().join("file");
    std::fs::write(&not_a_dir, "").unwrap();
    let blocked_app = self::app(vault.path(), Some(&not_a_dir), None);
    let (status, _, _) = call(&blocked_app, Method::GET, PINS, None, None).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}
