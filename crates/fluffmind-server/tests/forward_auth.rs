//! Forward-auth (PLAN-043 R5b): the identity header of a trusted proxy signs in (an account
//! in team mode, the owner of a solo lock); the same header from any other peer is stripped.

use std::net::SocketAddr;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use fluffmind_server::auth::{hash_secret, Lock, Secret, Store};
use fluffmind_server::config::{load_entries, VaultEntry};
use fluffmind_server::forward::ForwardAuth;
use fluffmind_server::server::{router, Config};
use fluffmind_server::team::{bootstrap_admin, Role, Subject};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

const PASSWORD: &str = "correct horse battery";
const PROXY: [u8; 4] = [10, 0, 0, 2];
const STRANGER: [u8; 4] = [203, 0, 113, 9];
const TOML: &str =
    "[auth]\nmode = \"users\"\n\n[[vaults]]\nid = \"handbook\"\npath = \"../vaults/handbook\"\n";

fn forward(auto_create: bool) -> ForwardAuth {
    ForwardAuth::new("Remote-Email", &["10.0.0.0/24".into()], auto_create).unwrap()
}

/// Team mode: `ann` reads handbook, `bob` is disabled, `admin` is the first admin.
fn team(auto_create: bool) -> (tempfile::TempDir, Router) {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    let vault = root.path().join("vaults/handbook");
    std::fs::create_dir_all(&vault).unwrap();
    std::fs::write(vault.join("welcome.md"), "# welcome\n").unwrap();
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("fluffmind.toml"), TOML).unwrap();
    bootstrap_admin(&data, Some("admin@example.org"), Some(PASSWORD)).unwrap();
    let store = Store::open(&data).unwrap();
    let hash = hash_secret(PASSWORD).unwrap();
    let ann = store
        .create_user("ann@example.org", "Ann", Some(&hash), false)
        .unwrap();
    store
        .set_grant("handbook", Subject::User(ann), Role::Read)
        .unwrap();
    let bob = store
        .create_user("bob@example.org", "Bob", Some(&hash), false)
        .unwrap();
    store.update_user(bob, None, None, Some(true)).unwrap();
    let app = router(Config {
        vaults: load_entries(&data).unwrap(),
        users: true,
        data_dir: Some(data),
        editable_vaults: true,
        forward: Some(forward(auto_create)),
        ..Default::default()
    })
    .unwrap();
    (root, app)
}

struct Answer {
    status: StatusCode,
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
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    Answer {
        status,
        text: String::from_utf8_lossy(&bytes).into_owned(),
    }
}

fn from(peer: [u8; 4], method: Method, uri: &str, headers: &[(&str, &str)]) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(uri);
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let mut request = builder.body(Body::empty()).unwrap();
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from((peer, 40000))));
    request
}

async fn get_as(app: &Router, peer: [u8; 4], uri: &str, identity: &str) -> Answer {
    call(
        app,
        from(peer, Method::GET, uri, &[("remote-email", identity)]),
    )
    .await
}

#[tokio::test]
async fn the_header_signs_in_from_the_proxy_only() {
    let (_root, app) = team(false);
    let ok = get_as(&app, PROXY, "/api/session", "ann@example.org").await;
    assert_eq!(ok.status, StatusCode::OK, "{}", ok.text);
    assert_eq!(ok.json()["user"]["email"], "ann@example.org");
    let vaults = get_as(&app, PROXY, "/api/vaults", "ANN@example.org").await;
    assert_eq!(
        vaults.json(),
        json!([{ "id": "handbook", "name": "handbook", "role": "read", "templates": "templates" }])
    );
    let note = get_as(
        &app,
        PROXY,
        "/core/v1/vaults/handbook/notes/welcome",
        "ann@example.org",
    )
    .await;
    assert_eq!(note.status, StatusCode::OK, "{}", note.text);

    // The same header from anyone else is stripped: no session, 401.
    for uri in [
        "/api/session",
        "/api/vaults",
        "/core/v1/vaults/handbook/notes/welcome",
    ] {
        let spoofed = get_as(&app, STRANGER, uri, "ann@example.org").await;
        assert_eq!(spoofed.status, StatusCode::UNAUTHORIZED, "{uri}");
    }
    let page = get_as(&app, STRANGER, "/", "admin@example.org").await;
    assert_eq!(page.status, StatusCode::UNAUTHORIZED);
    assert!(page.text.contains("<form"), "the sign-in page, not the app");
    // No peer address at all (never from a real socket): fail closed.
    let mut no_peer = from(
        PROXY,
        Method::GET,
        "/api/session",
        &[("remote-email", "ann@example.org")],
    );
    no_peer.extensions_mut().clear();
    assert_eq!(call(&app, no_peer).await.status, StatusCode::UNAUTHORIZED);
    // A forged X-Forwarded-For does not make a stranger a proxy.
    let forged = call(
        &app,
        from(
            STRANGER,
            Method::GET,
            "/api/session",
            &[
                ("remote-email", "ann@example.org"),
                ("x-forwarded-for", "10.0.0.2"),
            ],
        ),
    )
    .await;
    assert_eq!(forged.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_proxy_identity_keeps_its_role() {
    let (_root, app) = team(false);
    let write = call(
        &app,
        from(
            PROXY,
            Method::PUT,
            "/core/v1/vaults/handbook/notes/new",
            &[
                ("remote-email", "ann@example.org"),
                ("content-type", "application/json"),
            ],
        ),
    )
    .await;
    assert_eq!(write.status, StatusCode::FORBIDDEN, "ann only reads");
    let admin = get_as(&app, PROXY, "/api/admin/users", "admin@example.org").await;
    assert_eq!(admin.status, StatusCode::OK, "{}", admin.text);
}

#[tokio::test]
async fn an_unknown_or_disabled_identity_gets_a_clear_403() {
    let (_root, app) = team(false);
    let unknown = get_as(&app, PROXY, "/api/session", "carol@example.org").await;
    assert_eq!(unknown.status, StatusCode::FORBIDDEN);
    let message = unknown.json()["error"].as_str().unwrap().to_string();
    assert!(
        message.contains("matches no FluffMind account"),
        "{message}"
    );
    assert!(message.contains("ask an admin"), "{message}");
    // A page request gets a page to read (UI-8), the same for every reason: no account named.
    for who in ["carol@example.org", "bob@example.org"] {
        let page = get_as(&app, PROXY, "/", who).await;
        assert_eq!(
            page.status,
            StatusCode::FORBIDDEN,
            "a page too, never the app"
        );
        assert!(
            page.text.contains("You cannot sign in here"),
            "{}",
            page.text
        );
        assert!(!page.text.contains(who) && !page.text.contains("is disabled"));
        assert!(!page.text.contains("id=\"__nuxt\""));
    }

    let disabled = get_as(&app, PROXY, "/api/session", "bob@example.org").await;
    assert_eq!(disabled.status, StatusCode::FORBIDDEN);
    assert!(disabled.text.contains("disabled"), "{}", disabled.text);
}

#[tokio::test]
async fn auto_create_makes_an_account_without_a_password_or_a_grant() {
    let (_root, app) = team(true);
    let first = get_as(&app, PROXY, "/api/session", "carol@example.org").await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert_eq!(first.json()["user"]["name"], "carol");
    assert_eq!(first.json()["user"]["admin"], false);
    let again = get_as(&app, PROXY, "/api/session", "Carol@example.org").await;
    assert_eq!(
        again.json()["user"]["id"],
        first.json()["user"]["id"],
        "one account"
    );
    let vaults = get_as(&app, PROXY, "/api/vaults", "carol@example.org").await;
    assert_eq!(vaults.json(), json!([]), "no grant");
    // No password: the account opens through the proxy only.
    let mut login = from(
        STRANGER,
        Method::POST,
        "/login",
        &[("content-type", "application/json")],
    );
    *login.body_mut() = Body::from(
        json!({ "email": "carol@example.org", "password": "any guess at all" }).to_string(),
    );
    assert_eq!(call(&app, login).await.status, StatusCode::UNAUTHORIZED);
    // Still never for a disabled account, and an identity must be an email to be created.
    let disabled = get_as(&app, PROXY, "/api/session", "bob@example.org").await;
    assert_eq!(disabled.status, StatusCode::FORBIDDEN);
    let not_email = get_as(&app, PROXY, "/api/session", "carol").await;
    assert_eq!(not_email.status, StatusCode::FORBIDDEN);
    assert!(not_email.text.contains("no email"), "{}", not_email.text);
}

fn login_as(peer: [u8; 4], forwarded_for: &str, email: &str, password: &str) -> Request<Body> {
    let mut request = from(
        peer,
        Method::POST,
        "/login",
        &[
            (header::CONTENT_TYPE.as_str(), "application/json"),
            ("x-forwarded-for", forwarded_for),
        ],
    );
    *request.body_mut() = Body::from(json!({ "email": email, "password": password }).to_string());
    request
}

/// R5c: the proxy signs in the same account a password does, so the same pins.
#[tokio::test]
async fn the_proxy_identity_has_the_accounts_pins() {
    let (root, app) = team(false);
    let pins = "/api/vaults/handbook/prefs/pins";
    let mut put = from(
        PROXY,
        Method::PUT,
        pins,
        &[
            ("remote-email", "ANN@example.org"),
            ("content-type", "application/json"),
        ],
    );
    *put.body_mut() = Body::from(json!({ "pins": ["welcome"] }).to_string());
    let put = call(&app, put).await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.text);
    let read = get_as(&app, PROXY, pins, "ann@example.org").await;
    assert_eq!(read.json(), json!({ "pins": ["welcome"] }));
    // Stored on Ann's account (id 2, after the first admin), not on a proxy-only identity.
    let store = Store::open(&root.path().join("data")).unwrap();
    assert_eq!(store.pins(Some(2), "handbook").unwrap(), ["welcome"]);
    assert!(store.pins(None, "handbook").unwrap().is_empty());
}

#[tokio::test]
async fn behind_the_proxy_password_logins_are_limited_per_real_client() {
    let (_root, app) = team(false);
    // One client guesses through the proxy until it is locked out…
    for _ in 0..5 {
        let wrong = call(
            &app,
            login_as(PROXY, "198.51.100.7", "admin@example.org", "wrong guess"),
        )
        .await;
        assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
    }
    let locked = call(
        &app,
        login_as(PROXY, "198.51.100.7", "ann@example.org", PASSWORD),
    )
    .await;
    assert_eq!(locked.status, StatusCode::TOO_MANY_REQUESTS, "that client");
    // …while another client behind the same proxy still signs in.
    let other = call(
        &app,
        login_as(PROXY, "198.51.100.8", "ann@example.org", PASSWORD),
    )
    .await;
    assert_eq!(other.status, StatusCode::OK, "{}", other.text);
    // The guessed account is locked for password logins, never for the proxy sign-in.
    let admin = get_as(&app, PROXY, "/api/session", "admin@example.org").await;
    assert_eq!(admin.status, StatusCode::OK);
}

#[tokio::test]
async fn the_proxy_opens_a_solo_lock_as_the_owner() {
    let root = tempfile::tempdir().unwrap();
    let vault = root.path().join("vault");
    let data = root.path().join("data");
    std::fs::create_dir_all(&vault).unwrap();
    std::fs::write(vault.join("secret.md"), "# Secret\n").unwrap();
    let lock = Lock::new(Secret::Password, PASSWORD).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    let toml = format!("[auth]\nmode = \"password\"\nhash = \"{}\"\n", lock.hash);
    std::fs::write(data.join("fluffmind.toml"), toml).unwrap();
    let app = router(Config {
        vaults: vec![VaultEntry {
            id: "default".into(),
            path: vault,
            ..Default::default()
        }],
        lock: Some(lock),
        data_dir: Some(data),
        forward: Some(forward(false)),
        ..Default::default()
    })
    .unwrap();
    let uri = "/core/v1/vaults/default/notes/secret";
    let owner = get_as(&app, PROXY, uri, "owner").await;
    assert_eq!(owner.status, StatusCode::OK, "{}", owner.text);
    assert_eq!(owner.json()["note"]["title"], "Secret");
    let spoofed = get_as(&app, STRANGER, uri, "owner").await;
    assert_eq!(spoofed.status, StatusCode::UNAUTHORIZED);
    let session = get_as(&app, PROXY, "/api/session", "owner").await;
    assert_eq!(
        session.json(),
        json!({ "mode": "password", "git": false, "loopback": true, "lockEditable": true })
    );
}

#[tokio::test]
async fn an_open_instance_refuses_forward_auth() {
    let vault = tempfile::tempdir().unwrap();
    let error = router(Config {
        vaults: vec![VaultEntry {
            id: "default".into(),
            path: vault.path().to_path_buf(),
            ..Default::default()
        }],
        forward: Some(forward(false)),
        ..Default::default()
    })
    .err()
    .unwrap();
    assert!(
        error.contains("[forward_auth] needs an [auth] mode"),
        "{error}"
    );
}
