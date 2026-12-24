//! Public read-only links to one HTML page (ADR-033 § Public link, PLAN-051 § 3): the wrapper,
//! the single-use view id, expiry and revocation, the owner routes and the rate limits.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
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
const PAGE: &str = "<!doctype html><script>document.title = 'shared'</script>";
/// ADR-033's header, copied from the ADR on purpose.
const CSP: &str = "sandbox allow-scripts allow-forms allow-downloads; default-src 'none'; \
script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; connect-src https:; \
form-action 'none'; base-uri 'none'; object-src 'none'; worker-src 'none'; frame-ancestors 'self'";
const LINKS: &str = "/api/vaults/default/pages/links";

struct Fixture {
    vault: tempfile::TempDir,
    data: tempfile::TempDir,
    app: Router,
    cookie: String,
}

fn config(vault: PathBuf, data: PathBuf) -> Config {
    Config {
        vaults: vec![VaultEntry {
            id: "default".into(),
            path: vault,
            ..Default::default()
        }],
        data_dir: Some(data),
        ..Default::default()
    }
}

fn write_pages(vault: &std::path::Path) {
    std::fs::create_dir_all(vault.join("site")).unwrap();
    for rel in ["a.html", "site/b.html"] {
        std::fs::write(vault.join(rel), PAGE).unwrap();
    }
    std::fs::write(vault.join("note.md"), "# Note\n").unwrap();
}

/// A locked solo instance with the owner's session.
async fn solo_with(secret: Secret, value: &str, forward: Option<ForwardAuth>) -> Fixture {
    let vault = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    write_pages(vault.path());
    let lock = Lock::new(secret, value).unwrap();
    let toml = format!(
        "[auth]\nmode = \"{}\"\nhash = \"{}\"\n",
        secret.name(),
        lock.hash
    );
    std::fs::write(data.path().join("fluffmind.toml"), toml).unwrap();
    let app = router(Config {
        lock: Some(lock),
        forward,
        ..config(vault.path().into(), data.path().into())
    })
    .unwrap();
    let body = json!({ "secret": value });
    let answer = call(&app, request(Method::POST, "/login", Some(body), None)).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    let cookie = cookie_of(&answer);
    Fixture {
        vault,
        data,
        app,
        cookie,
    }
}

async fn solo() -> Fixture {
    solo_with(Secret::Password, PASSWORD, None).await
}

struct Answer {
    status: StatusCode,
    headers: HeaderMap,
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

fn request(method: Method, uri: &str, body: Option<Value>, cookie: Option<&str>) -> Request<Body> {
    let mut builder = Request::builder().method(method.clone()).uri(uri);
    if method != Method::GET && method != Method::HEAD {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    if let Some(cookie) = cookie {
        builder = builder.header(header::COOKIE, cookie);
    }
    builder
        .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
        .unwrap()
}

fn cookie_of(answer: &Answer) -> String {
    let set = answer.headers[header::SET_COOKIE].to_str().unwrap();
    set.split(';').next().unwrap().to_string()
}

/// A stranger's GET: no cookie, from `peer`.
async fn visit_from(app: &Router, uri: &str, peer: [u8; 4]) -> Answer {
    let mut request = request(Method::GET, uri, None, None);
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from((peer, 50000))));
    call(app, request).await
}

async fn visit(app: &Router, uri: &str) -> Answer {
    visit_from(app, uri, [203, 0, 113, 1]).await
}

async fn create(app: &Router, cookie: &str, body: Value) -> Answer {
    call(app, request(Method::POST, LINKS, Some(body), Some(cookie))).await
}

/// A link to `path`: its `/s/…` URL and its id.
async fn link(app: &Router, cookie: &str, path: &str) -> (String, String) {
    let answer = create(app, cookie, json!({ "path": path })).await;
    assert_eq!(answer.status, StatusCode::CREATED, "{}", answer.text);
    let json = answer.json();
    (
        json["link"].as_str().unwrap().to_string(),
        json["id"].as_str().unwrap().to_string(),
    )
}

/// The frame URL the wrapper at `url` minted.
async fn frame_of(app: &Router, url: &str) -> String {
    let wrapper = visit(app, url).await;
    assert_eq!(wrapper.status, StatusCode::OK, "{}", wrapper.text);
    src(&wrapper.text)
}

fn src(wrapper: &str) -> String {
    let (_, rest) = wrapper.split_once("src=\"").unwrap();
    rest.split('"').next().unwrap().to_string()
}

/// The headers every answer under `/s/` carries.
fn assert_private(answer: &Answer, what: &str) {
    for (name, value) in [
        ("cache-control", "private, no-store"),
        ("x-robots-tag", "noindex"),
        ("referrer-policy", "no-referrer"),
    ] {
        let got: Vec<_> = answer.headers.get_all(name).iter().collect();
        assert_eq!(got, [value], "{what}: {name}");
    }
    assert!(!answer.headers.contains_key(header::SET_COOKIE), "{what}");
}

fn sql(data: &std::path::Path, statement: &str) {
    rusqlite::Connection::open(data.join("fluffmind.db"))
        .unwrap()
        .execute(statement, [])
        .unwrap();
}

#[tokio::test]
async fn a_stranger_reads_the_page_once_per_view_on_a_solo_lock() {
    for (secret, value) in [(Secret::Password, PASSWORD), (Secret::Pin, "424242")] {
        let fixture = solo_with(secret, value, None).await;
        let app = &fixture.app;
        let (url, _) = link(app, &fixture.cookie, "a.html").await;
        let token = url.strip_prefix("/s/").unwrap();
        assert_eq!(token.len(), 64);

        let wrapper = visit(app, &url).await;
        assert_eq!(wrapper.status, StatusCode::OK, "{}", wrapper.text);
        assert_private(&wrapper, "wrapper");
        assert!(!wrapper.text.contains("<script"), "no script at all");
        assert!(!wrapper.text.contains(token) && !wrapper.text.contains("document.title"));
        assert!(wrapper.text.contains("Shared HTML page, sandboxed"));
        assert!(wrapper
            .text
            .contains(r#"sandbox="allow-scripts allow-forms allow-downloads""#));
        assert!(!wrapper.text.contains("allow-same-origin"));
        let frame = src(&wrapper.text);
        let id = frame.strip_prefix("/s/v/").unwrap();
        assert!(id.len() == 64 && id != token);

        // The same answer for someone signed in: no cookie set, no logged-in session.
        let request = request(Method::GET, &frame, None, Some(&fixture.cookie));
        let page = call(app, request).await;
        assert_eq!(page.status, StatusCode::OK, "{}", page.text);
        assert_eq!(page.text, PAGE);
        assert_private(&page, "frame");
        assert_eq!(page.headers[header::CONTENT_SECURITY_POLICY], CSP);
        assert_eq!(
            page.headers[header::CONTENT_TYPE],
            "text/html; charset=utf-8"
        );

        let spent = visit(app, &frame).await;
        assert_eq!(spent.status, StatusCode::NOT_FOUND);
        assert_private(&spent, "spent");
        assert!(!spent.text.contains("document.title"));
        // A reload of the wrapper is a new view.
        let again = frame_of(app, &url).await;
        assert_ne!(again, frame);
        assert_eq!(visit(app, &again).await.status, StatusCode::OK);
    }
}

#[tokio::test]
async fn head_mints_and_spends_nothing() {
    let fixture = solo().await;
    let app = &fixture.app;
    let (url, _) = link(app, &fixture.cookie, "a.html").await;
    let head = call(app, request(Method::HEAD, &url, None, None)).await;
    assert_eq!(head.status, StatusCode::OK);
    let frame = frame_of(app, &url).await;
    let head = call(app, request(Method::HEAD, &frame, None, None)).await;
    assert_eq!(head.status, StatusCode::OK);
    assert_eq!(visit(app, &frame).await.status, StatusCode::OK);
    let views: i64 = rusqlite::Connection::open(fixture.data.path().join("fluffmind.db"))
        .unwrap()
        .query_row("SELECT COUNT(*) FROM page_view", [], |r| r.get(0))
        .unwrap();
    assert_eq!(views, 0);
}

#[tokio::test]
async fn head_on_a_view_answers_as_get_does_without_the_page() {
    let fixture = solo().await;
    let app = &fixture.app;
    let (url, _) = link(app, &fixture.cookie, "a.html").await;
    let frame = frame_of(app, &url).await;
    let head = call(app, request(Method::HEAD, &frame, None, None)).await;
    let page = visit(app, &frame).await;
    assert_eq!(head.status, page.status);
    assert_eq!(head.text, "");
    assert_eq!(head.headers[header::CONTENT_LENGTH], PAGE.len().to_string());
    assert_eq!(head.headers, page.headers);
    let spent = call(app, request(Method::HEAD, &frame, None, None)).await;
    assert_eq!(spent.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_owner_chooses_the_expiry() {
    let fixture = solo().await;
    let app = &fixture.app;
    for (body, days) in [
        (json!({ "path": "a.html" }), Some(7)),
        (json!({ "path": "a.html", "expiry": "30d" }), Some(30)),
        (json!({ "path": "a.html", "expiry": "never" }), None),
    ] {
        let answer = create(app, &fixture.cookie, body.clone()).await;
        assert_eq!(answer.status, StatusCode::CREATED, "{}", answer.text);
        let json = answer.json();
        let lasts = json["expiresAt"]
            .as_i64()
            .map(|end| end - json["createdAt"].as_i64().unwrap());
        assert_eq!(lasts, days.map(|d| d * 24 * 3600), "{body}");
    }
    for bad in [
        json!({ "path": "a.html", "expiry": "31d" }),
        json!({ "path": "a.html", "expiry": null }),
        json!({}),
    ] {
        let answer = create(app, &fixture.cookie, bad.clone()).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{bad}");
    }
    // HTML pages only.
    for path in ["note.md", "note", "missing.html", "../a.html"] {
        let answer = create(app, &fixture.cookie, json!({ "path": path })).await;
        assert!(answer.status.is_client_error(), "{path}: {}", answer.status);
    }
    // The token is nowhere in plain.
    let (url, _) = link(app, &fixture.cookie, "a.html").await;
    let list = call(
        app,
        request(Method::GET, LINKS, None, Some(&fixture.cookie)),
    )
    .await;
    let links = list.json()["links"].as_array().unwrap().clone();
    assert_eq!(links.len(), 4);
    assert!(!list.text.contains(&url[3..]), "{}", list.text);
    let stored: i64 = rusqlite::Connection::open(fixture.data.path().join("fluffmind.db"))
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM page_link WHERE token_key = ?1",
            [&url[3..]],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(stored, 0);
}

#[tokio::test]
async fn revoked_expired_and_unknown_are_404() {
    let fixture = solo().await;
    let app = &fixture.app;
    let cookie = &fixture.cookie;
    let (first, first_id) = link(app, cookie, "a.html").await;
    let (second, _) = link(app, cookie, "a.html").await;
    let pending = frame_of(app, &first).await;

    let revoke = format!("{LINKS}/{first_id}");
    let answer = call(
        app,
        request(Method::DELETE, &revoke, Some(json!({})), Some(cookie)),
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    assert_eq!(visit(app, &first).await.status, StatusCode::NOT_FOUND);
    assert_eq!(visit(app, &pending).await.status, StatusCode::NOT_FOUND);
    let again = call(
        app,
        request(Method::DELETE, &revoke, Some(json!({})), Some(cookie)),
    )
    .await;
    assert_eq!(again.status, StatusCode::NOT_FOUND);
    // The other link to the same file stays.
    let other = frame_of(app, &second).await;
    assert_eq!(visit(app, &other).await.status, StatusCode::OK);

    // An expired view id of a live link.
    let pending = frame_of(app, &second).await;
    sql(fixture.data.path(), "UPDATE page_view SET expires_at = 1");
    assert_eq!(visit(app, &pending).await.status, StatusCode::NOT_FOUND);
    // An expired link, and the view it had pending.
    let pending = frame_of(app, &second).await;
    sql(fixture.data.path(), "UPDATE page_link SET expires_at = 1");
    assert_eq!(visit(app, &second).await.status, StatusCode::NOT_FOUND);
    assert_eq!(visit(app, &pending).await.status, StatusCode::NOT_FOUND);

    let unknown = format!("/s/{}", "0".repeat(64));
    let answer = visit(app, &unknown).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    assert_private(&answer, "unknown");
}

#[tokio::test]
async fn nothing_else_under_s_answers_or_reaches_the_app() {
    let fixture = solo().await;
    let app = &fixture.app;
    let (url, _) = link(app, &fixture.cookie, "a.html").await;
    let deeper = format!("{url}/x");
    for uri in [
        "/s",
        "/s/",
        "/s/v",
        "/s/v/",
        "/s/a/b",
        "/s/v/a/b",
        deeper.as_str(),
    ] {
        for cookie in [None, Some(fixture.cookie.as_str())] {
            let answer = call(app, request(Method::GET, uri, None, cookie)).await;
            assert_eq!(answer.status, StatusCode::NOT_FOUND, "{uri}");
            assert_private(&answer, uri);
        }
    }
    // Read only, with or without the owner's session (H11a).
    for method in [Method::PUT, Method::POST, Method::DELETE, Method::PATCH] {
        for cookie in [None, Some(fixture.cookie.as_str())] {
            let answer = call(app, request(method.clone(), &url, Some(json!({})), cookie)).await;
            assert_eq!(answer.status, StatusCode::NOT_FOUND, "{method}");
        }
    }
    let page = std::fs::read_to_string(fixture.vault.path().join("a.html")).unwrap();
    assert_eq!(page, PAGE);
}

#[tokio::test]
async fn views_and_failed_lookups_have_their_own_limits() {
    let fixture = solo().await;
    let app = &fixture.app;
    let (url, _) = link(app, &fixture.cookie, "a.html").await;
    let limited = |answer: Answer| {
        assert_eq!(
            answer.status,
            StatusCode::TOO_MANY_REQUESTS,
            "{}",
            answer.text
        );
        let wait: u64 = answer.headers[header::RETRY_AFTER]
            .to_str()
            .unwrap()
            .parse()
            .unwrap();
        assert!((1..=61).contains(&wait), "{wait}");
        assert_private(&answer, "429");
    };

    // 30 views a minute per client; reading the framed page is not a view of its own.
    for n in 0..30 {
        let frame = src(&visit_from(app, &url, [198, 51, 100, 1]).await.text);
        let page = visit_from(app, &frame, [198, 51, 100, 1]).await;
        assert_eq!(page.status, StatusCode::OK, "view {n}");
    }
    limited(visit_from(app, &url, [198, 51, 100, 1]).await);
    let other = visit_from(app, &url, [198, 51, 100, 2]).await;
    assert_eq!(other.status, StatusCode::OK);

    // 10 failed lookups a minute per client, tokens and view ids together.
    for n in 0..10 {
        let uri = if n % 2 == 0 { "/s/nope" } else { "/s/v/nope" };
        let answer = visit_from(app, uri, [198, 51, 100, 3]).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "try {n}");
    }
    limited(visit_from(app, "/s/nope", [198, 51, 100, 3]).await);
    limited(visit_from(app, &url, [198, 51, 100, 3]).await);
    assert_eq!(
        visit_from(app, &url, [198, 51, 100, 4]).await.status,
        StatusCode::OK
    );

    // Neither counted as a login: that client signs in, with all its tries left.
    for peer in [[198, 51, 100, 1], [198, 51, 100, 3]] {
        let mut wrong = request(
            Method::POST,
            "/login",
            Some(json!({ "secret": "no" })),
            None,
        );
        wrong
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::from((peer, 50000))));
        let wrong = call(app, wrong).await;
        assert_eq!(wrong.status, StatusCode::UNAUTHORIZED, "{}", wrong.text);
        assert_eq!(wrong.json()["attemptsLeft"], 4);
    }
}

#[tokio::test]
async fn behind_a_trusted_proxy_each_client_has_its_own_limit() {
    let forward = ForwardAuth::new("Remote-User", &["10.0.0.2".into()], false).unwrap();
    let fixture = solo_with(Secret::Password, PASSWORD, Some(forward)).await;
    let app = &fixture.app;
    let try_as = |client: &'static str| {
        let mut request = request(Method::GET, "/s/nope", None, None);
        request
            .headers_mut()
            .insert("x-forwarded-for", client.parse().unwrap());
        request
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::from(([10, 0, 0, 2], 50000))));
        call(app, request)
    };
    for _ in 0..10 {
        assert_eq!(try_as("203.0.113.5").await.status, StatusCode::NOT_FOUND);
    }
    assert_eq!(
        try_as("203.0.113.5").await.status,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(try_as("203.0.113.6").await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn moving_or_deleting_a_folder_revokes_the_links_in_it() {
    let fixture = solo().await;
    let app = &fixture.app;
    let cookie = &fixture.cookie;
    let (root, _) = link(app, cookie, "a.html").await;
    let (inside, _) = link(app, cookie, "site/b.html").await;
    let moved = call(
        app,
        request(
            Method::PATCH,
            "/api/folders/site",
            Some(json!({ "newPath": "other" })),
            Some(cookie),
        ),
    )
    .await;
    assert_eq!(moved.status, StatusCode::OK, "{}", moved.text);
    // A new file at the old path is not published by the old link.
    std::fs::create_dir_all(fixture.vault.path().join("site")).unwrap();
    std::fs::write(fixture.vault.path().join("site/b.html"), "secret").unwrap();
    assert_eq!(visit(app, &inside).await.status, StatusCode::NOT_FOUND);
    assert_eq!(visit(app, &root).await.status, StatusCode::OK);

    let (inside, _) = link(app, cookie, "other/b.html").await;
    let deleted = call(
        app,
        request(
            Method::DELETE,
            // The vault trims the name it is given: the revocation follows it.
            "/api/folders/%20other?recursive=1",
            Some(json!({ "permanent": true })),
            Some(cookie),
        ),
    )
    .await;
    assert_eq!(deleted.status, StatusCode::OK, "{}", deleted.text);
    assert_eq!(visit(app, &inside).await.status, StatusCode::NOT_FOUND);
    let list = call(app, request(Method::GET, LINKS, None, Some(cookie))).await;
    assert_eq!(list.json()["links"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn an_open_instance_has_no_links() {
    let vault = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    write_pages(vault.path());
    // A link made while the instance was not open answers nothing either.
    let closed = router(config(vault.path().into(), data.path().into())).unwrap();
    let (url, _) = link(&closed, "", "a.html").await;
    drop(closed);
    let app = router(Config {
        allow_open: true,
        ..config(vault.path().into(), data.path().into())
    })
    .unwrap();
    assert_eq!(visit(&app, &url).await.status, StatusCode::NOT_FOUND);
    let answer = create(&app, "", json!({ "path": "a.html" })).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND, "{}", answer.text);
    let list = call(&app, request(Method::GET, LINKS, None, None)).await;
    assert_eq!(list.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_link_lasts_while_its_creator_owns_the_vault() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    write_pages(&root.path().join("vaults/handbook"));
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        data.join("fluffmind.toml"),
        "[auth]\nmode = \"users\"\n\n[[vaults]]\nid = \"handbook\"\npath = \"../vaults/handbook\"\n",
    )
    .unwrap();
    bootstrap_admin(&data, Some("admin@example.org"), Some(PASSWORD)).unwrap();
    let store = Store::open(&data).unwrap();
    let hash = hash_secret(PASSWORD).unwrap();
    let mut ids = HashMap::new();
    for who in ["owner", "writer"] {
        let email = format!("{who}@example.org");
        ids.insert(
            who,
            store.create_user(&email, who, Some(&hash), false).unwrap(),
        );
    }
    let grant = |who: &str, role| {
        store
            .set_grant("handbook", Subject::User(ids[who]), role)
            .unwrap()
    };
    grant("owner", Role::Owner);
    grant("writer", Role::Write);
    let app = router(Config {
        vaults: load_entries(&data).unwrap(),
        users: true,
        data_dir: Some(data.clone()),
        editable_vaults: true,
        ..Default::default()
    })
    .unwrap();
    let sign_in = |who: &'static str| {
        let app = app.clone();
        async move {
            let body = json!({ "email": format!("{who}@example.org"), "password": PASSWORD });
            cookie_of(&call(&app, request(Method::POST, "/login", Some(body), None)).await)
        }
    };
    let links = "/api/vaults/handbook/pages/links";
    let post = |cookie: String| {
        let body = json!({ "path": "a.html" });
        call(
            &app,
            request(Method::POST, links, Some(body), Some(&cookie)),
        )
    };

    // A writer cannot create one.
    let writer = sign_in("writer").await;
    assert_eq!(post(writer).await.status, StatusCode::FORBIDDEN);
    let owner = sign_in("owner").await;
    let created = post(owner).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let url = created.json()["link"].as_str().unwrap().to_string();
    assert_eq!(visit(&app, &url).await.status, StatusCode::OK);

    let admin = sign_in("admin").await;
    let active = || {
        let admin = admin.clone();
        let app = app.clone();
        async move {
            let list = call(&app, request(Method::GET, links, None, Some(&admin))).await;
            list.json()["links"][0]["active"].clone()
        }
    };
    let pending = frame_of(&app, &url).await;
    grant("owner", Role::Write);
    assert_eq!(visit(&app, &url).await.status, StatusCode::NOT_FOUND);
    assert_eq!(visit(&app, &pending).await.status, StatusCode::NOT_FOUND);
    assert_eq!(active().await, false);
    grant("owner", Role::Owner);
    assert_eq!(visit(&app, &url).await.status, StatusCode::OK);
    assert_eq!(active().await, true);
    sql(&data, "UPDATE user SET disabled = 1 WHERE name = 'owner'");
    assert_eq!(visit(&app, &url).await.status, StatusCode::NOT_FOUND);
    sql(&data, "UPDATE user SET disabled = 0 WHERE name = 'owner'");

    // A vault pointed at another folder serves none of its old links, same file name or not.
    let entry = "/api/admin/vaults/handbook";
    let elsewhere = root.path().join("vaults/elsewhere");
    write_pages(&elsewhere);
    let pointed = call(
        &app,
        request(
            Method::PUT,
            entry,
            Some(json!({ "path": elsewhere })),
            Some(&admin),
        ),
    )
    .await;
    assert_eq!(pointed.status, StatusCode::OK, "{}", pointed.text);
    assert_eq!(visit(&app, &url).await.status, StatusCode::NOT_FOUND);
    assert_eq!(active().await, false);

    // Removing the vault removes its links: a new vault of the same id starts with none.
    let removed = call(
        &app,
        request(Method::DELETE, entry, Some(json!({})), Some(&admin)),
    )
    .await;
    assert_eq!(removed.status, StatusCode::OK, "{}", removed.text);
    let count: i64 = rusqlite::Connection::open(data.join("fluffmind.db"))
        .unwrap()
        .query_row("SELECT COUNT(*) FROM page_link", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 0);
}
