//! Remote servers (RS2, ADR-025 § 4–6): a solo loopback instance adds, lists, renames, signs in
//! again to and removes other FluffMind servers (here: second in-process instances on loopback
//! ports), holding one device credential each that no answer ever shows.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use fluffmind_server::auth::{hash_secret, Lock, Secret, Store};
use fluffmind_server::config::VaultEntry;
use fluffmind_server::forward::ForwardAuth;
use fluffmind_server::server::{router, Config};
use fluffmind_server::team::{bootstrap_admin, Role, Subject};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

const PASSWORD: &str = "correct horse battery";
const PIN: &str = "424242";

struct Instance {
    _dir: tempfile::TempDir,
    data: std::path::PathBuf,
    app: Router,
}

/// A solo instance with one vault `notes`, `lock` as `fluffmind serve` reads it.
fn solo(lock: Option<(Secret, &str)>, allow_open: bool, secure_cookie: bool) -> Instance {
    solo_with(lock, allow_open, secure_cookie, None)
}

fn solo_with(
    lock: Option<(Secret, &str)>,
    allow_open: bool,
    secure_cookie: bool,
    forward: Option<ForwardAuth>,
) -> Instance {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path().join("notes");
    let data = dir.path().join("data");
    std::fs::create_dir_all(&vault).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(vault.join("welcome.md"), "# Welcome\n").unwrap();
    let lock = lock.map(|(secret, value)| {
        let lock = Lock::new(secret, value).unwrap();
        let toml = format!(
            "[auth]\nmode = \"{}\"\nhash = \"{}\"\n",
            secret.name(),
            lock.hash
        );
        std::fs::write(data.join("fluffmind.toml"), toml).unwrap();
        lock
    });
    let app = router(Config {
        vaults: vec![VaultEntry {
            id: "notes".into(),
            path: vault,
            ..Default::default()
        }],
        lock,
        allow_open,
        data_dir: Some(data.clone()),
        secure_cookie,
        forward,
        ..Default::default()
    })
    .unwrap();
    Instance {
        _dir: dir,
        data,
        app,
    }
}

/// A team instance: `member@example.org` reads vault `notes` only.
fn team() -> Instance {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    for vault in ["notes", "private"] {
        std::fs::create_dir_all(dir.path().join(vault)).unwrap();
    }
    bootstrap_admin(&data, Some("admin@example.org"), Some(PASSWORD)).unwrap();
    let store = Store::open(&data).unwrap();
    let hash = hash_secret(PASSWORD).unwrap();
    let member = store
        .create_user("member@example.org", "member", Some(&hash), false)
        .unwrap();
    store
        .set_grant("notes", Subject::User(member), Role::Read)
        .unwrap();
    // `notes` keeps its templates in another folder (PRD-049 § 6).
    let vaults = ["notes", "private"].map(|id| VaultEntry {
        id: id.into(),
        path: dir.path().join(id),
        templates: (id == "notes").then(|| "meta/templates".into()),
        ..Default::default()
    });
    let app = router(Config {
        vaults: vaults.to_vec(),
        users: true,
        data_dir: Some(data.clone()),
        ..Default::default()
    })
    .unwrap();
    Instance {
        _dir: dir,
        data,
        app,
    }
}

/// Serves `app` on a loopback port (`http://127.0.0.1:<port>`); the task ends with the test.
async fn serve(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let service = app.into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, service).await });
    origin
}

struct Answer {
    status: StatusCode,
    headers: axum::http::HeaderMap,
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
    let headers = response.headers().clone();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    Answer {
        status,
        headers,
        text: String::from_utf8_lossy(&bytes).into_owned(),
    }
}

fn request(method: Method, uri: &str, body: Option<Value>) -> Request<Body> {
    let mut builder = Request::builder().method(method.clone()).uri(uri);
    if method != Method::GET {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    let body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
    builder.body(body).unwrap()
}

/// The stored credential of remote `id`.
fn stored(data: &Path, id: &str) -> (Option<String>, Value) {
    let conn = rusqlite::Connection::open(data.join("fluffmind.db")).unwrap();
    conn.query_row(
        "SELECT token, vaults FROM remote WHERE id = ?1",
        [id],
        |row| {
            let vaults: String = row.get(1)?;
            Ok((row.get(0)?, serde_json::from_str(&vaults).unwrap()))
        },
    )
    .unwrap()
}

/// The remote answers `GET /api/vaults` to this credential.
async fn remote_status(remote: &Router, token: &str) -> StatusCode {
    let mut vaults = request(Method::GET, "/api/vaults", None);
    vaults.headers_mut().insert(
        header::AUTHORIZATION,
        format!("Bearer {token}").parse().unwrap(),
    );
    call(remote, vaults).await.status
}

/// Add (a wrong secret first), list, rename, lose the credential on the remote, sign in again,
/// remove: against `remote`, whose readable vaults for this account are `vaults`.
async fn round_trip(remote: &Instance, email: Option<&str>, secret: &str, vaults: Value) {
    let origin = serve(remote.app.clone()).await;
    let local = solo(None, false, false);
    let app = &local.app;
    let mut answers = Vec::new();
    // The SPA shows Settings → Servers where the registry exists (RS5).
    let local_session = call(app, request(Method::GET, "/api/session", None)).await;
    assert_eq!(
        local_session.json()["remotes"],
        true,
        "{}",
        local_session.text
    );

    let wrong = json!({ "url": origin, "email": email, "secret": "wrong-guess-0" });
    let wrong = call(app, request(Method::POST, "/api/remotes", Some(wrong))).await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED, "{}", wrong.text);
    assert_eq!(wrong.json()["attemptsLeft"], 4, "{}", wrong.text);
    answers.push(wrong.text);

    let body = json!({ "url": origin, "name": "Dedibox", "email": email, "secret": secret });
    let added = call(app, request(Method::POST, "/api/remotes", Some(body))).await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);
    assert_eq!(
        added.json(),
        json!({ "id": "dedibox", "name": "Dedibox", "origin": origin, "account": email, "status": "online", "api": 2 })
    );
    answers.push(added.text);
    let (token, listed) = stored(&local.data, "dedibox");
    let token = token.unwrap();
    assert!(token.starts_with("fm_device_"), "the credential is stored");
    assert_eq!(listed, vaults, "the last vault list is kept");
    // The switcher gets each remote vault's templates folder from that list (PRD-049 § 6).
    let local_vaults = call(app, request(Method::GET, "/api/vaults", None))
        .await
        .json();
    assert_eq!(local_vaults[1]["id"], "dedibox~notes", "{local_vaults}");
    assert_eq!(local_vaults[1]["templates"], vaults[0]["templates"]);
    // The probe keeps the remote's `history` capability (ADR-036 § 11).
    assert_eq!(local_vaults[1]["server"]["history"], true, "{local_vaults}");
    assert_eq!(remote_status(&remote.app, &token).await, StatusCode::OK);
    // A device credential never learns of the remote's own registry (solo or team).
    let mut device_session = request(Method::GET, "/api/session", None);
    device_session.headers_mut().insert(
        header::AUTHORIZATION,
        format!("Bearer {token}").parse().unwrap(),
    );
    let device_session = call(&remote.app, device_session).await;
    assert_eq!(
        device_session.status,
        StatusCode::OK,
        "{}",
        device_session.text
    );
    assert!(
        device_session.json().get("remotes").is_none(),
        "{}",
        device_session.text
    );
    if email.is_none() {
        // …which the same solo server tells its own browser session.
        let mut owner = request(Method::GET, "/api/session", None);
        let cookie = session(&remote.app, secret).await;
        owner
            .headers_mut()
            .insert(header::COOKIE, cookie.parse().unwrap());
        assert_eq!(call(&remote.app, owner).await.json()["remotes"], true);
    }

    let again = json!({ "url": format!("{origin}/"), "secret": secret, "email": email });
    let again = call(app, request(Method::POST, "/api/remotes", Some(again))).await;
    assert_eq!(again.status, StatusCode::CONFLICT, "{}", again.text);

    let renamed = call(
        app,
        request(
            Method::PATCH,
            "/api/remotes/dedibox",
            Some(json!({ "name": "Home server" })),
        ),
    )
    .await;
    assert_eq!(renamed.json()["name"], "Home server", "{}", renamed.text);
    let list = call(app, request(Method::GET, "/api/remotes", None)).await;
    assert_eq!(list.json()[0]["status"], "online", "{}", list.text);
    assert_eq!(list.json()[0]["name"], "Home server");
    answers.push(list.text);

    // The device is signed out on the remote: the next probe drops the credential.
    let mut logout = request(Method::POST, "/logout", Some(json!({})));
    logout.headers_mut().insert(
        header::AUTHORIZATION,
        format!("Bearer {token}").parse().unwrap(),
    );
    assert_eq!(call(&remote.app, logout).await.status, StatusCode::OK);
    let list = call(app, request(Method::GET, "/api/remotes", None)).await;
    assert_eq!(list.json()[0]["status"], "signed-out", "{}", list.text);
    assert_eq!(stored(&local.data, "dedibox").0, None);
    answers.push(list.text);

    // A team server keeps the account's email: the password alone signs in again.
    let sign_in = call(
        app,
        request(
            Method::POST,
            "/api/remotes/dedibox/sign-in",
            Some(json!({ "secret": secret })),
        ),
    )
    .await;
    assert_eq!(sign_in.status, StatusCode::OK, "{}", sign_in.text);
    assert_eq!(sign_in.json()["status"], "online");
    assert_eq!(sign_in.json()["account"], json!(email));
    answers.push(sign_in.text);
    let token = stored(&local.data, "dedibox").0.unwrap();
    assert_eq!(remote_status(&remote.app, &token).await, StatusCode::OK);

    let removed = call(app, request(Method::DELETE, "/api/remotes/dedibox", None)).await;
    assert_eq!(removed.status, StatusCode::OK, "{}", removed.text);
    let list = call(app, request(Method::GET, "/api/remotes", None)).await;
    assert_eq!(list.json(), json!([]));
    assert_eq!(
        remote_status(&remote.app, &token).await,
        StatusCode::UNAUTHORIZED,
        "removing signs the device out of the remote"
    );

    for text in answers {
        assert!(!text.contains("fm_device_"), "{text}");
        assert!(!text.contains(secret), "{text}");
    }
}

#[tokio::test]
async fn a_solo_password_server_round_trip() {
    let remote = solo(Some((Secret::Password, PASSWORD)), false, false);
    let vaults =
        json!([{ "id": "notes", "name": "notes", "role": "owner", "templates": "templates" }]);
    round_trip(&remote, None, PASSWORD, vaults).await;
}

#[tokio::test]
async fn a_solo_pin_server_round_trip_over_a_loopback_ip() {
    let remote = solo(Some((Secret::Pin, PIN)), false, false);
    let vaults =
        json!([{ "id": "notes", "name": "notes", "role": "owner", "templates": "templates" }]);
    round_trip(&remote, None, PIN, vaults).await;
}

#[tokio::test]
async fn a_team_server_round_trip_sees_the_granted_vaults_only() {
    let remote = team();
    let vaults =
        json!([{ "id": "notes", "name": "notes", "role": "read", "templates": "meta/templates" }]);
    round_trip(&remote, Some("member@example.org"), PASSWORD, vaults).await;
    // Without an email a team server cannot sign in.
    let origin = serve(remote.app.clone()).await;
    let local = solo(None, false, false);
    let body = json!({ "url": origin, "secret": PASSWORD });
    let answer = call(
        &local.app,
        request(Method::POST, "/api/remotes", Some(body)),
    )
    .await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{}", answer.text);
    assert_eq!(answer.json()["reason"], "email");
}

#[tokio::test]
async fn an_open_server_or_another_api_is_refused_before_any_login() {
    let local = solo(None, false, false);
    let open = solo(None, false, false);
    let origin = serve(open.app.clone()).await;
    let body = json!({ "url": origin, "secret": PASSWORD });
    let answer = call(
        &local.app,
        request(Method::POST, "/api/remotes", Some(body)),
    )
    .await;
    assert_eq!(answer.status, StatusCode::BAD_GATEWAY);
    assert_eq!(
        answer.json(),
        json!({ "reason": "no-lock", "error": "This server has no lock: set a password on it first" })
    );

    // A newer server, and an older one (API 1: no agent relay, card A10).
    for api in [3, 1] {
        let logins = Arc::new(AtomicUsize::new(0));
        let counted = logins.clone();
        let other = Router::new()
            .route(
                "/health",
                get(move || async move {
                    Json(
                        json!({ "ok": true, "app": "fluffmind", "api": api, "signIn": "password" }),
                    )
                }),
            )
            .route(
                "/login",
                post(move || {
                    counted.fetch_add(1, Ordering::SeqCst);
                    async move { Json(json!({ "token": "fm_device_x", "api": api })) }
                }),
            );
        let origin = serve(other).await;
        let body = json!({ "url": origin, "secret": PASSWORD });
        let answer = call(
            &local.app,
            request(Method::POST, "/api/remotes", Some(body)),
        )
        .await;
        assert_eq!(
            answer.json()["reason"],
            "incompatible",
            "{api}: {}",
            answer.text
        );
        assert_eq!(
            logins.load(Ordering::SeqCst),
            0,
            "{api}: a login was attempted"
        );
    }

    // An SSO proxy answers its own sign-in page.
    let proxy = Router::new().fallback(|| async {
        axum::response::Html("<html><body>Sign in with your company</body></html>")
    });
    let origin = serve(proxy).await;
    let body = json!({ "url": origin, "secret": PASSWORD });
    let answer = call(
        &local.app,
        request(Method::POST, "/api/remotes", Some(body)),
    )
    .await;
    assert_eq!(answer.json()["reason"], "sso", "{}", answer.text);
    assert_eq!(answer.status, StatusCode::BAD_GATEWAY);

    let list = call(&local.app, request(Method::GET, "/api/remotes", None)).await;
    assert_eq!(list.json(), json!([]), "nothing was added");
}

#[tokio::test]
async fn a_lockout_passes_through_and_is_never_retried() {
    let remote = solo(Some((Secret::Pin, PIN)), false, false);
    let origin = serve(remote.app.clone()).await;
    let local = solo(None, false, false);
    let mut last = None;
    for _ in 0..6 {
        let body = json!({ "url": origin, "secret": "000000" });
        last = Some(
            call(
                &local.app,
                request(Method::POST, "/api/remotes", Some(body)),
            )
            .await,
        );
    }
    let locked = last.unwrap();
    assert_eq!(
        locked.status,
        StatusCode::TOO_MANY_REQUESTS,
        "{}",
        locked.text
    );
    let wait = locked.json()["retryAfter"].as_u64().unwrap();
    assert!(wait > 0);
    assert_eq!(
        locked.headers[header::RETRY_AFTER],
        wait.to_string().as_str()
    );
}

#[tokio::test]
async fn bad_requests_change_nothing() {
    let local = solo(None, false, false);
    let app = &local.app;
    for body in [
        json!({ "url": "http://example.org", "secret": "x" }),
        json!({ "url": "http://localhost:8788", "secret": "x" }),
        json!({ "url": "https://notes.example.org/path", "secret": "x" }),
        json!({ "url": "https://notes.example.org" }),
        json!({ "url": "https://notes.example.org", "secret": "" }),
        json!({ "url": "https://notes.example.org", "secret": "x", "name": "" }),
        json!({ "url": "https://notes.example.org", "secret": "x", "name": "a\nb" }),
    ] {
        let answer = call(
            app,
            request(Method::POST, "/api/remotes", Some(body.clone())),
        )
        .await;
        assert_eq!(
            answer.status,
            StatusCode::BAD_REQUEST,
            "{body}: {}",
            answer.text
        );
    }
    for (method, uri, body) in [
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
    ] {
        let answer = call(app, request(method.clone(), uri, body)).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{method} {uri}");
    }
}

/// `GET /api/remotes` with these headers.
fn list_with(headers: &[(&'static str, &str)], cookie: Option<&str>) -> Request<Body> {
    let mut list = request(Method::GET, "/api/remotes", None);
    for (name, value) in headers {
        list.headers_mut().insert(*name, value.parse().unwrap());
    }
    if let Some(cookie) = cookie {
        list.headers_mut()
            .insert(header::COOKIE, cookie.parse().unwrap());
    }
    list
}

async fn session(app: &Router, secret: &str) -> String {
    let login = request(Method::POST, "/login", Some(json!({ "secret": secret })));
    let answer = call(app, login).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    let set = answer.headers[header::SET_COOKIE].to_str().unwrap();
    set.split(';').next().unwrap().to_string()
}

#[tokio::test]
async fn only_a_page_of_this_machine_reaches_the_registry() {
    let open = solo(None, false, false);
    let pin = solo(Some((Secret::Pin, PIN)), false, false);
    let password = solo(Some((Secret::Password, PASSWORD)), false, false);
    let pin_cookie = session(&pin.app, PIN).await;
    let password_cookie = session(&password.app, PASSWORD).await;
    for (app, cookie) in [
        (&open.app, None),
        (&pin.app, Some(pin_cookie.as_str())),
        // A password lock turns the gate's own Host check off; the registry keeps its own.
        (&password.app, Some(password_cookie.as_str())),
    ] {
        for (headers, expected) in [
            (vec![("host", "evil.example:8788")], StatusCode::FORBIDDEN),
            (vec![("host", "evil.example")], StatusCode::FORBIDDEN),
            (
                vec![("host", "127.0.0.1:8788"), ("sec-fetch-site", "cross-site")],
                StatusCode::FORBIDDEN,
            ),
            (
                vec![
                    ("host", "127.0.0.1:8788"),
                    ("sec-fetch-site", "same-origin"),
                ],
                StatusCode::OK,
            ),
            (vec![("host", "localhost:8788")], StatusCode::OK),
            (vec![("host", "[::1]:8788")], StatusCode::OK),
            // A reverse proxy on the same host relays the network to the loopback bind.
            (
                vec![
                    ("host", "127.0.0.1:8788"),
                    ("x-forwarded-for", "203.0.113.9"),
                ],
                StatusCode::FORBIDDEN,
            ),
            (
                vec![("host", "127.0.0.1:8788"), ("forwarded", "for=203.0.113.9")],
                StatusCode::FORBIDDEN,
            ),
        ] {
            let answer = call(app, list_with(&headers, cookie)).await;
            assert_eq!(
                answer.status, expected,
                "{headers:?} {cookie:?}: {}",
                answer.text
            );
        }
    }
    // Locked: a session first, as everywhere.
    let answer = call(&pin.app, list_with(&[("host", "127.0.0.1:8788")], None)).await;
    assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn neither_an_allow_open_nor_a_forward_auth_instance_has_a_registry() {
    let open = solo(None, true, false);
    let forward = ForwardAuth::new("Remote-Email", &["10.0.0.0/24".into()], false).unwrap();
    let proxied = solo_with(Some((Secret::Pin, PIN)), false, false, Some(forward));
    let cookie = session(&proxied.app, PIN).await;
    for (local, cookie) in [(&open, None), (&proxied, Some(cookie.as_str()))] {
        assert_no_registry(local, cookie).await;
    }
}

async fn assert_no_registry(local: &Instance, cookie: Option<&str>) {
    let mut session = request(Method::GET, "/api/session", None);
    if let Some(cookie) = cookie {
        session
            .headers_mut()
            .insert(header::COOKIE, cookie.parse().unwrap());
    }
    let session = call(&local.app, session).await;
    assert_eq!(session.status, StatusCode::OK, "{}", session.text);
    assert!(session.json().get("remotes").is_none(), "{}", session.text);
    for (method, uri, body) in [
        (Method::GET, "/api/remotes", None),
        (
            Method::POST,
            "/api/remotes",
            Some(json!({ "url": "http://127.0.0.1:1", "secret": "x" })),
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
    ] {
        let mut request = request(method.clone(), uri, body);
        if let Some(cookie) = cookie {
            request
                .headers_mut()
                .insert(header::COOKIE, cookie.parse().unwrap());
        }
        let answer = call(&local.app, request).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{method} {uri}");
    }
}

/// A fake remote (FluffMind, API 2, a password) whose `/login` answer `login` makes from its
/// `mode`; `/logout` records the bearer it got.
async fn fake_remote(
    mode: Arc<AtomicUsize>,
    login: impl Fn(usize) -> Value + Clone + Send + Sync + 'static,
) -> (String, Arc<Mutex<Vec<String>>>) {
    let logouts = Arc::new(Mutex::new(Vec::new()));
    let logged = logouts.clone();
    let app = Router::new()
        .route(
            "/health",
            get(|| async {
                Json(json!({ "ok": true, "app": "fluffmind", "api": 2, "signIn": "password" }))
            }),
        )
        .route(
            "/login",
            post(move || {
                let answer = login(mode.load(Ordering::SeqCst));
                async move { Json(answer) }
            }),
        )
        .route(
            "/logout",
            post(move |headers: axum::http::HeaderMap| {
                let bearer = headers[header::AUTHORIZATION].to_str().unwrap().to_string();
                logged.lock().unwrap().push(bearer);
                async { Json(json!({ "ok": true })) }
            }),
        )
        .route("/api/vaults", get(|| async { Json(json!([])) }));
    (serve(app).await, logouts)
}

#[tokio::test]
async fn a_credential_that_is_not_kept_is_signed_out_of_the_remote() {
    let local = solo(None, false, false);
    let mode = Arc::new(AtomicUsize::new(0));
    let origin = Arc::new(Mutex::new(String::new()));
    let (db, at) = (local.data.join("fluffmind.db"), origin.clone());
    let (url, logouts) = fake_remote(mode.clone(), move |mode| {
        let conn = rusqlite::Connection::open(&db).unwrap();
        let origin = at.lock().unwrap().clone();
        let token = match mode {
            1 => return json!({ "token": "fm_device_newer", "api": 3 }),
            2 => return json!({ "token": "not-a-device", "api": 2 }),
            // Added meanwhile (another tab): the insert fails.
            3 => {
                conn.execute(
                    "INSERT INTO remote (id, name, origin, status) VALUES ('other', 'other', ?1, 'offline')",
                    [&origin],
                )
                .unwrap();
                "fm_device_raced"
            }
            // Removed meanwhile: the sign-in has no row to store into.
            4 => {
                conn.execute("DELETE FROM remote", []).unwrap();
                "fm_device_late"
            }
            _ => "fm_device_kept",
        };
        json!({ "token": token, "api": 2 })
    })
    .await;
    *origin.lock().unwrap() = url.clone();
    let add = || {
        let body = json!({ "url": url, "name": "Fake", "secret": PASSWORD });
        call(
            &local.app,
            request(Method::POST, "/api/remotes", Some(body)),
        )
    };
    for (step, status, bearer) in [
        (1, StatusCode::BAD_GATEWAY, "fm_device_newer"),
        (2, StatusCode::BAD_GATEWAY, "not-a-device"),
        (3, StatusCode::CONFLICT, "fm_device_raced"),
    ] {
        mode.store(step, Ordering::SeqCst);
        let answer = add().await;
        assert_eq!(answer.status, status, "{step}: {}", answer.text);
        let last = logouts.lock().unwrap().last().cloned();
        assert_eq!(last, Some(format!("Bearer {bearer}")), "{step}");
    }
    let conn = rusqlite::Connection::open(local.data.join("fluffmind.db")).unwrap();
    conn.execute("DELETE FROM remote", []).unwrap();

    mode.store(0, Ordering::SeqCst);
    assert_eq!(add().await.status, StatusCode::CREATED);
    mode.store(4, Ordering::SeqCst);
    let sign_in = call(
        &local.app,
        request(
            Method::POST,
            "/api/remotes/fake/sign-in",
            Some(json!({ "secret": PASSWORD })),
        ),
    )
    .await;
    assert_eq!(sign_in.status, StatusCode::NOT_FOUND, "{}", sign_in.text);
    let all = logouts.lock().unwrap().clone();
    assert_eq!(
        all.last().map(String::as_str),
        Some("Bearer fm_device_late")
    );
    assert!(
        !all.contains(&"Bearer fm_device_kept".to_string()),
        "{all:?}"
    );
}
