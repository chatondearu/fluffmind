//! The proxy of remote vaults (RS3, ADR-025 § 1–2, 6–7): on a solo loopback instance, a UI call
//! on vault `<server>~<vault>` reaches that server (here: a second in-process instance, or a
//! fake one that records what it gets) with its device credential and comes back unchanged.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::response::IntoResponse;
use axum::{Json, Router};
use fluffmind_server::agent;
use fluffmind_server::auth::{hash_secret, Lock, Secret, Store};
use fluffmind_server::config::VaultEntry;
use fluffmind_server::server::{router, Config};
use fluffmind_server::team::{bootstrap_admin, Role, Subject};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

const PASSWORD: &str = "correct horse battery";
const DEVICE: &str = "fm_device_secret";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

struct Instance {
    _dir: tempfile::TempDir,
    data: std::path::PathBuf,
    app: Router,
}

/// A local solo instance with one vault `notes`; `lock` and `token` as `fluffmind serve` reads
/// them.
fn local(lock: Option<(Secret, &str)>, token: Option<&str>) -> Instance {
    local_linked(lock, token, None)
}

/// `local`, a desktop whose agent switches write `cli_link`'s credentials file (card A4).
fn local_linked(
    lock: Option<(Secret, &str)>,
    token: Option<&str>,
    cli_link: Option<agent::CliLink>,
) -> Instance {
    let dir = tempfile::tempdir().unwrap();
    let vault = dir.path().join("notes");
    let data = dir.path().join("data");
    std::fs::create_dir_all(&vault).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(vault.join("local.md"), "# Local\n").unwrap();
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
        token: token.map(str::to_string),
        data_dir: Some(data.clone()),
        cli_link,
        ..Default::default()
    })
    .unwrap();
    Instance {
        _dir: dir,
        data,
        app,
    }
}

/// A team server: `writer@` writes and `reader@` reads vault `notes`; `private` is neither's.
fn team() -> Instance {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    for vault in ["notes", "private"] {
        std::fs::create_dir_all(dir.path().join(vault)).unwrap();
    }
    let notes = dir.path().join("notes");
    std::fs::write(
        notes.join("welcome.md"),
        "---\ntags: [start]\n---\n# Welcome\n\nSee [[guide]].\n",
    )
    .unwrap();
    std::fs::write(notes.join("guide.md"), "# Guide\n\nBack to [[welcome]].\n").unwrap();
    std::fs::create_dir_all(notes.join("attachments")).unwrap();
    std::fs::write(notes.join("attachments/pic.png"), PNG).unwrap();
    std::fs::write(notes.join("attachments/doc.pdf"), b"%PDF-1.4\n%\n").unwrap();
    std::fs::create_dir_all(notes.join(".foam/templates")).unwrap();
    std::fs::write(
        notes.join(".foam/templates/daily-note.md"),
        "# $CURRENT_YEAR\n",
    )
    .unwrap();
    bootstrap_admin(&data, Some("admin@example.org"), Some(PASSWORD)).unwrap();
    let store = Store::open(&data).unwrap();
    let hash = hash_secret(PASSWORD).unwrap();
    for (email, role) in [
        ("writer@example.org", Role::Write),
        ("reader@example.org", Role::Read),
    ] {
        let user = store.create_user(email, email, Some(&hash), false).unwrap();
        store.set_grant("notes", Subject::User(user), role).unwrap();
    }
    let vaults = ["notes", "private"].map(|id| VaultEntry {
        id: id.into(),
        path: dir.path().join(id),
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

fn request(method: Method, uri: &str, body: Option<Value>) -> Request<Body> {
    let mut builder = Request::builder().method(method.clone()).uri(uri);
    if method != Method::GET {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    let body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
    builder.body(body).unwrap()
}

fn with(mut request: Request<Body>, headers: &[(&'static str, &str)]) -> Request<Body> {
    for (name, value) in headers {
        request.headers_mut().insert(*name, value.parse().unwrap());
    }
    request
}

/// `uri` with `vault=<vault>` added to its query.
fn on(uri: &str, vault: &str) -> String {
    let sep = if uri.contains('?') { '&' } else { '?' };
    format!("{uri}{sep}vault={vault}")
}

/// The stored credential and status of remote `id`.
fn stored(data: &Path, id: &str) -> (Option<String>, String) {
    let conn = rusqlite::Connection::open(data.join("fluffmind.db")).unwrap();
    conn.query_row(
        "SELECT token, status FROM remote WHERE id = ?1",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .unwrap()
}

/// Registers `origin` as remote `id` with credential `DEVICE` and vault `notes`, as RS2 leaves
/// it after a sign-in (no request to the remote).
fn register(local: &Instance, id: &str, origin: &str) {
    let conn = rusqlite::Connection::open(local.data.join("fluffmind.db")).unwrap();
    conn.execute(
        "INSERT INTO remote (id, name, origin, token, api, status, checked_at, vaults) \
         VALUES (?1, ?1, ?2, ?3, 1, 'online', strftime('%s', 'now'), ?4)",
        rusqlite::params![
            id,
            origin,
            DEVICE,
            json!([{ "id": "notes", "name": "Notes", "role": "write" }]).to_string()
        ],
    )
    .unwrap();
}

/// What a fake remote got: method, path and query, headers.
type Seen = Arc<Mutex<Vec<(Method, String, HeaderMap)>>>;

/// A remote that records every request and answers `status` with a JSON body, a `Set-Cookie`
/// and a `Retry-After`.
async fn fake(status: Arc<Mutex<StatusCode>>) -> (String, Seen) {
    let seen: Seen = Arc::default();
    let log = seen.clone();
    let app = Router::new().fallback(move |request: Request<Body>| {
        let log = log.clone();
        let status = *status.lock().unwrap();
        async move {
            let uri = request.uri().to_string();
            log.lock()
                .unwrap()
                .push((request.method().clone(), uri, request.headers().clone()));
            let mut response = (status, Json(json!({ "ok": true }))).into_response();
            let headers = response.headers_mut();
            headers.insert(header::SET_COOKIE, "fm_session=remote".parse().unwrap());
            headers.insert(header::RETRY_AFTER, "7".parse().unwrap());
            headers.insert("x-remote", "1".parse().unwrap());
            response
        }
    });
    (serve(app).await, seen)
}

/// PRD-051 edit: a page save is relayed past the 16 MiB bound of every other call, and its
/// answer stays JSON (no page headers).
#[tokio::test]
async fn a_20_mib_page_save_relays() {
    let app = Router::new().fallback(|body: axum::body::Body| async {
        let body = axum::body::to_bytes(body, usize::MAX).await.unwrap();
        axum::Json(json!({ "received": body.len() }))
    });
    let origin = serve(app).await;
    let local = local(None, None);
    register(&local, "dedibox", &origin);
    let body = json!({ "text": "x".repeat(20 * 1024 * 1024), "expectedContentHash": "0" });
    let size = body.to_string().len();
    let uri = "/api/pages/a.html?vault=dedibox~notes";
    let save = call(&local.app, request(Method::PUT, uri, Some(body))).await;
    assert_eq!(save.status, StatusCode::OK, "{}", save.text);
    assert_eq!(save.json()["received"], size);
    // The relay's inert sandbox, not a page's.
    let csp = save.headers["content-security-policy"].to_str().unwrap();
    assert!(!csp.contains("allow-scripts"), "{csp}");
}

/// ADR-033 / H13a: a page of a remote vault carries this binary's headers, whatever the remote
/// sends; only a save writes to it.
#[tokio::test]
async fn a_remote_page_carries_the_local_sandbox_headers() {
    let app = Router::new().fallback(|| async {
        let weak = [
            (header::CONTENT_TYPE, "text/plain"),
            (header::CONTENT_SECURITY_POLICY, "sandbox allow-same-origin"),
            (header::CONTENT_DISPOSITION, "attachment"),
        ];
        (weak, "<p>remote</p>")
    });
    let origin = serve(app).await;
    let local = local(None, None);
    register(&local, "dedibox", &origin);

    let uri = "/api/pages/a.html?vault=dedibox~notes";
    let page = call(&local.app, request(Method::GET, uri, None)).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.text);
    assert_eq!(page.text, "<p>remote</p>");
    // The same rule as a local page (card android-12): `cross-origin` for the app's own frame.
    assert_eq!(page.headers["cross-origin-resource-policy"], "same-origin");
    let mut framed = request(Method::GET, uri, None);
    for (name, value) in [
        ("sec-fetch-dest", "iframe"),
        ("sec-fetch-site", "same-origin"),
    ] {
        framed.headers_mut().insert(name, value.parse().unwrap());
    }
    let framed = call(&local.app, framed).await;
    assert_eq!(
        framed.headers["cross-origin-resource-policy"],
        "cross-origin"
    );
    // A link inside a remote page asks cross-site: the relay refuses it, as it refuses every
    // cross-site request (ADR-025 § 5), so no header of it matters. Another port stays strict.
    for (site, status) in [
        ("cross-site", StatusCode::FORBIDDEN),
        ("same-site", StatusCode::OK),
    ] {
        let mut framed = request(Method::GET, uri, None);
        for (name, value) in [("sec-fetch-dest", "iframe"), ("sec-fetch-site", site)] {
            framed.headers_mut().insert(name, value.parse().unwrap());
        }
        let framed = call(&local.app, framed).await;
        assert_eq!(framed.status, status, "{site}");
        if status == StatusCode::OK {
            assert_eq!(
                framed.headers["cross-origin-resource-policy"],
                "same-origin"
            );
        }
    }
    assert_eq!(page.headers["content-type"], "text/html; charset=utf-8");
    let csp: Vec<_> = page
        .headers
        .get_all("content-security-policy")
        .iter()
        .collect();
    assert_eq!(csp.len(), 1);
    let csp = csp[0].to_str().unwrap();
    assert!(csp.starts_with("sandbox allow-scripts allow-forms allow-downloads; "));
    assert!(!csp.contains("allow-same-origin"));
    assert_eq!(page.headers["referrer-policy"], "no-referrer");
    assert!(!page.headers.contains_key("content-disposition"));

    let write = call(&local.app, request(Method::DELETE, uri, Some(json!({})))).await;
    assert_eq!(write.status, StatusCode::METHOD_NOT_ALLOWED);
}

/// H13a: public page links are made on the server that stores the file; creating, listing or
/// revoking one on a remote vault never leaves this machine.
#[tokio::test]
async fn a_public_page_link_is_never_relayed() {
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let seen = calls.clone();
    let app = Router::new().fallback(move || {
        seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        async { "relayed" }
    });
    let origin = serve(app).await;
    let local = local(None, None);
    register(&local, "dedibox", &origin);

    let links = "/api/vaults/dedibox~notes/pages/links";
    let one = format!("{links}/x");
    for (method, uri, body) in [
        (Method::GET, links, None),
        (Method::POST, links, Some(json!({ "path": "a.html" }))),
        (Method::DELETE, one.as_str(), Some(json!({}))),
    ] {
        let answer = call(&local.app, request(method.clone(), uri, body)).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{method} {uri}");
    }
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
}

/// ADR-036 § 9: the history and trash routes are UI vault routes, relayed to the remote's own
/// store on its vault id, whatever the method.
#[tokio::test]
async fn history_calls_are_relayed_to_the_remote_vault() {
    let app = Router::new().fallback(|request: axum::extract::Request| async move {
        let line = format!("{} {}", request.method(), request.uri());
        axum::Json(json!({ "line": line }))
    });
    let origin = serve(app).await;
    let local = local(None, None);
    register(&local, "dedibox", &origin);
    for (method, uri, expected) in [
        (
            Method::GET,
            "/api/history?id=a&vault=dedibox~notes",
            "GET /api/history?id=a&vault=notes",
        ),
        (
            Method::GET,
            "/api/history/3?vault=dedibox~notes",
            "GET /api/history/3?vault=notes",
        ),
        (
            Method::POST,
            "/api/history/3/restore?vault=dedibox~notes",
            "POST /api/history/3/restore?vault=notes",
        ),
        (
            Method::DELETE,
            "/api/history/3?vault=dedibox~notes",
            "DELETE /api/history/3?vault=notes",
        ),
        (
            Method::DELETE,
            "/api/history?id=a&vault=dedibox~notes",
            "DELETE /api/history?id=a&vault=notes",
        ),
        (
            Method::GET,
            "/api/trash?vault=dedibox~notes",
            "GET /api/trash?vault=notes",
        ),
        (
            Method::GET,
            "/api/trash/2/files/a.md?vault=dedibox~notes",
            "GET /api/trash/2/files/a.md?vault=notes",
        ),
        (
            Method::POST,
            "/api/trash/2/restore?vault=dedibox~notes",
            "POST /api/trash/2/restore?vault=notes",
        ),
        (
            Method::DELETE,
            "/api/trash/2?vault=dedibox~notes",
            "DELETE /api/trash/2?vault=notes",
        ),
        (
            Method::POST,
            "/api/trash/empty?vault=dedibox~notes",
            "POST /api/trash/empty?vault=notes",
        ),
    ] {
        let body = (method != Method::GET).then(|| json!({ "expectedContentHash": "0" }));
        let answer = call(&local.app, request(method, uri, body)).await;
        assert_eq!(answer.status, StatusCode::OK, "{uri}: {}", answer.text);
        assert_eq!(answer.json()["line"], expected);
    }
}

/// Adds `origin` to `local` through `/api/remotes` (RS2) as `email`: remote `dedibox`.
async fn add(local: &Instance, origin: &str, email: &str) {
    let body = json!({ "url": origin, "name": "Dedibox", "email": email, "secret": PASSWORD });
    let added = call(
        &local.app,
        request(Method::POST, "/api/remotes", Some(body)),
    )
    .await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);
}

/// The same call through the local proxy (on `dedibox~notes`) and straight to the remote with
/// the stored credential (on `notes`): same status, same JSON.
async fn same(local: &Instance, remote: &Router, method: Method, uri: &str, body: Option<Value>) {
    let proxied = call(
        &local.app,
        request(method.clone(), &on(uri, "dedibox~notes"), body.clone()),
    )
    .await;
    let token = stored(&local.data, "dedibox").0.unwrap();
    let auth = format!("Bearer {token}");
    let direct = call(
        remote,
        with(
            request(method.clone(), &on(uri, "notes"), body),
            &[("authorization", &auth)],
        ),
    )
    .await;
    assert_eq!(
        proxied.status, direct.status,
        "{method} {uri}: {}",
        proxied.text
    );
    assert_eq!(proxied.json(), direct.json(), "{method} {uri}");
    assert_ne!(
        proxied.json(),
        Value::Null,
        "{method} {uri}: {}",
        proxied.text
    );
}

#[tokio::test]
async fn every_ui_call_on_a_remote_vault_answers_as_the_remote_does() {
    let remote = team();
    let origin = serve(remote.app.clone()).await;
    let local = local(None, None);
    add(&local, &origin, "writer@example.org").await;
    let app = &local.app;

    // The switcher lists the local vault, then the remote's readable ones; that remote's moves
    // rewrite links (`relink` of its `/health`, PRD-047 Q1) and it takes attachment writes.
    let vaults = call(app, request(Method::GET, "/api/vaults", None)).await;
    assert_eq!(
        vaults.json(),
        json!([
            { "id": "notes", "name": "notes", "role": "owner", "templates": "templates" },
            { "id": "dedibox~notes", "name": "notes", "role": "write",
              "server": { "id": "dedibox", "name": "Dedibox", "origin": origin, "relink": true,
                          "attachmentWrites": true, "history": true },
              "status": "online", "templates": "templates" },
        ])
    );

    let reads = [
        "/api/notes",
        "/api/notes/welcome",
        "/api/graph",
        "/api/search?q=welcome",
        "/api/daily-template",
        "/api/sync-status",
    ];
    for uri in reads {
        same(&local, &remote.app, Method::GET, uri, None).await;
    }
    let notes = call(
        app,
        request(Method::GET, "/api/notes?vault=dedibox~notes", None),
    )
    .await;
    assert!(notes.text.contains("\"start\""), "tags: {}", notes.text);

    // Writes land on the remote and answer as it does.
    let ok = |answer: &Answer| assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    let body = json!({ "id": "ideas", "content": "# Ideas\n" });
    let created = call(
        app,
        request(Method::POST, "/api/notes?vault=dedibox~notes", Some(body)),
    )
    .await;
    ok(&created);
    let hash = created.json()["contentHash"].as_str().unwrap().to_string();
    assert_eq!(created.json()["committed"], false);
    let body = json!({ "content": "# Ideas\n\nMore.\n", "expectedContentHash": hash });
    let saved = call(
        app,
        request(
            Method::PUT,
            "/api/notes/ideas?vault=dedibox~notes",
            Some(body),
        ),
    )
    .await;
    ok(&saved);
    // A stale hash: the remote's 409 passes through.
    let body = json!({ "content": "# Lost\n", "expectedContentHash": hash });
    let stale = call(
        app,
        request(
            Method::PUT,
            "/api/notes/ideas?vault=dedibox~notes",
            Some(body),
        ),
    )
    .await;
    assert_eq!(stale.status, StatusCode::CONFLICT, "{}", stale.text);
    for (method, uri, body) in [
        (
            Method::PATCH,
            "/api/notes/ideas",
            json!({ "newId": "projects/ideas" }),
        ),
        (Method::POST, "/api/folders", json!({ "path": "archive" })),
        (
            Method::PATCH,
            "/api/folders/archive",
            json!({ "newPath": "old" }),
        ),
        (Method::POST, "/api/sync/snapshot", json!({})),
    ] {
        let answer = call(
            app,
            request(method.clone(), &on(uri, "dedibox~notes"), Some(body)),
        )
        .await;
        ok(&answer);
    }
    let pins = json!({ "pins": ["welcome", "projects/ideas"] });
    let pinned = call(
        app,
        request(
            Method::PUT,
            "/api/vaults/dedibox~notes/prefs/pins",
            Some(pins.clone()),
        ),
    )
    .await;
    ok(&pinned);
    assert_eq!(pinned.json(), pins);
    let pins = call(
        app,
        request(Method::GET, "/api/vaults/dedibox~notes/prefs/pins", None),
    )
    .await;
    assert_eq!(pins.json()["pins"], json!(["welcome", "projects/ideas"]));
    for uri in reads.iter().chain(&["/api/notes/projects/ideas"]) {
        same(&local, &remote.app, Method::GET, uri, None).await;
    }
    let read = call(
        app,
        request(
            Method::GET,
            "/api/notes/projects/ideas?vault=dedibox~notes",
            None,
        ),
    )
    .await;
    assert!(read.text.contains("More."), "{}", read.text);

    for uri in ["/api/notes/projects/ideas", "/api/folders/old"] {
        let deleted = call(
            app,
            request(Method::DELETE, &on(uri, "dedibox~notes"), Some(json!({}))),
        )
        .await;
        ok(&deleted);
    }
    same(&local, &remote.app, Method::GET, "/api/notes", None).await;
    let gone = call(
        app,
        request(
            Method::GET,
            "/api/notes/projects/ideas?vault=dedibox~notes",
            None,
        ),
    )
    .await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND, "{}", gone.text);
    // The local vault is untouched.
    let mine = call(app, request(Method::GET, "/api/notes?vault=notes", None)).await;
    assert!(mine.text.contains("\"local\""), "{}", mine.text);
    assert!(!mine.text.contains("welcome"), "{}", mine.text);

    // A `read` grant: the remote's 403 passes through, reads still work.
    let reader = self::local(None, None);
    add(&reader, &origin, "reader@example.org").await;
    let body = json!({ "content": "# No\n" });
    let refused = call(
        &reader.app,
        request(
            Method::PUT,
            "/api/notes/welcome?vault=dedibox~notes",
            Some(body),
        ),
    )
    .await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN, "{}", refused.text);
    same(
        &reader,
        &remote.app,
        Method::GET,
        "/api/notes/welcome",
        None,
    )
    .await;
    // Neither the other vault nor a vault the account cannot read.
    for vault in ["dedibox~private", "dedibox~nope"] {
        let answer = call(
            &reader.app,
            request(Method::GET, &on("/api/notes", vault), None),
        )
        .await;
        assert_eq!(
            answer.status,
            StatusCode::FORBIDDEN,
            "{vault}: {}",
            answer.text
        );
    }
}

/// PRD-049 § 9 D12: the template routes name their vault in the path; relayed with the
/// remote's id, read with the `read` role.
#[tokio::test]
async fn the_templates_of_a_remote_vault_are_read_through_the_proxy() {
    let remote = team();
    let templates = remote._dir.path().join("notes/templates");
    std::fs::create_dir_all(&templates).unwrap();
    std::fs::write(templates.join("My idea.md"), "date: {{date}}\n").unwrap();
    let origin = serve(remote.app.clone()).await;
    let local = local(None, None);
    add(&local, &origin, "reader@example.org").await;
    let get = |uri: &str| request(Method::GET, uri, None);

    let base = "/api/vaults/dedibox~notes/templates/files";
    let list = call(&local.app, get(base)).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    assert_eq!(
        list.json()["templates"][0]["path"],
        "templates/My idea.md",
        "{}",
        list.text
    );
    let one = call(&local.app, get(&format!("{base}/templates/My%20idea.md"))).await;
    assert_eq!(one.status, StatusCode::OK, "{}", one.text);
    assert_eq!(one.json()["text"], "date: {{date}}\n");
    // A vault the account cannot read: the remote's 403.
    let refused = call(
        &local.app,
        get("/api/vaults/dedibox~private/templates/files"),
    )
    .await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN, "{}", refused.text);
}

#[tokio::test]
async fn only_allowlisted_routes_on_a_valid_registered_vault_leave() {
    let status = Arc::new(Mutex::new(StatusCode::OK));
    let (origin, seen) = fake(status).await;
    let local = local(None, None);
    register(&local, "fake", &origin);
    let app = &local.app;
    for (method, uri) in [
        (Method::GET, "/api/session?vault=fake~notes"),
        (Method::GET, "/api/vaults?vault=fake~notes"),
        (Method::GET, "/api/remotes?vault=fake~notes"),
        (Method::GET, "/api/admin/vaults?vault=fake~notes"),
        (Method::GET, "/api/devices?vault=fake~notes"),
        (Method::GET, "/api/nope?vault=fake~notes"),
        (Method::GET, "/api/vaults/nope~notes/agent"),
        (Method::GET, "/core/v1/vaults/fake~notes/notes"),
        (Method::GET, "/api/notes?vault=a~b~c"),
        (Method::GET, "/api/notes?vault=~notes"),
        (Method::GET, "/api/notes?vault=fake~"),
        (Method::GET, "/api/notes?vault=fake~notes~x"),
        (Method::GET, "/api/notes?vault=fake~.."),
        (Method::GET, "/api/notes?vault=fake%7Enotes"),
        (Method::GET, "/api/notes?vault=nope~notes"),
        (Method::GET, "/api/vaults/nope~notes/prefs/pins"),
        (Method::GET, "/api/notes/../admin/vaults?vault=fake~notes"),
        (
            Method::GET,
            "/api/notes/%2e%2e/admin/vaults?vault=fake~notes",
        ),
        (
            Method::GET,
            "/api/notes/a/%2E./../../health?vault=fake~notes",
        ),
        (Method::GET, "/api/notes/./a?vault=fake~notes"),
    ] {
        let answer = call(app, request(method.clone(), uri, None)).await;
        assert!(
            answer.status.is_client_error(),
            "{method} {uri}: {} {}",
            answer.status,
            answer.text
        );
        assert!(seen.lock().unwrap().is_empty(), "{method} {uri} left");
    }
    // A remote vault's agent switch is this app's own (card A10): answered here.
    let switch = call(
        app,
        request(Method::GET, "/api/vaults/fake~notes/agent", None),
    )
    .await;
    assert_eq!(switch.status, StatusCode::OK, "{}", switch.text);
    assert_eq!(switch.json()["agentEnabled"], false);
    assert!(seen.lock().unwrap().is_empty());
    for method in [
        Method::OPTIONS,
        Method::TRACE,
        Method::from_bytes(b"PROPFIND").unwrap(),
    ] {
        let answer = call(
            app,
            request(method.clone(), "/api/notes?vault=fake~notes", None),
        )
        .await;
        assert_eq!(answer.status, StatusCode::METHOD_NOT_ALLOWED, "{method}");
        assert!(seen.lock().unwrap().is_empty(), "{method} left");
    }

    // An encoded slash stays in the note id: the remote's own guards judge it.
    let kept = call(
        app,
        request(Method::GET, "/api/notes/a%2F..%2Fb?vault=fake~notes", None),
    )
    .await;
    assert_eq!(kept.status, StatusCode::OK, "{}", kept.text);
    // Plain keys go as given; `vault` (however spelled) names the remote's vault, once.
    let search = call(
        app,
        request(
            Method::GET,
            "/api/search?q=a%20b&vault=fake~notes&limit=3&vault=x&%76ault=y&Vault=z&a.b=1&%zz=1",
            None,
        ),
    )
    .await;
    assert_eq!(search.status, StatusCode::OK, "{}", search.text);
    let pins = call(
        app,
        request(Method::GET, "/api/vaults/fake~notes/prefs/pins", None),
    )
    .await;
    assert_eq!(pins.status, StatusCode::OK, "{}", pins.text);
    let paths: Vec<String> = seen.lock().unwrap().iter().map(|s| s.1.clone()).collect();
    assert_eq!(
        paths,
        [
            "/api/notes/a%2F..%2Fb?vault=notes",
            "/api/search?q=a%20b&limit=3&vault=notes",
            "/api/vaults/notes/prefs/pins",
        ]
    );
}

#[tokio::test]
async fn no_local_credential_goes_out_and_no_remote_cookie_comes_back() {
    let status = Arc::new(Mutex::new(StatusCode::OK));
    let (origin, seen) = fake(status).await;
    // A core token too: it must not reach the remote either.
    let local = local(None, Some("core-token"));
    register(&local, "fake", &origin);
    let body = json!({ "content": "# Hi\n" });
    let saved = call(
        &local.app,
        with(
            request(
                Method::PUT,
                "/api/notes/hi?vault=fake~notes",
                Some(body.clone()),
            ),
            &[
                ("authorization", "Bearer core-token"),
                ("cookie", "fm_session=local"),
                ("accept", "application/json"),
                ("x-custom", "1"),
                ("host", "127.0.0.1:8788"),
            ],
        ),
    )
    .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    assert_eq!(saved.json(), json!({ "ok": true }));
    assert!(!saved.headers.contains_key(header::SET_COOKIE));
    assert!(!saved.headers.contains_key("x-remote"));
    assert_eq!(saved.headers[header::RETRY_AFTER], "7");
    assert_eq!(saved.headers[header::CONTENT_TYPE], "application/json");
    assert_eq!(saved.headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");

    let seen = seen.lock().unwrap();
    let (method, uri, headers) = &seen[0];
    assert_eq!(
        (method, uri.as_str()),
        (&Method::PUT, "/api/notes/hi?vault=notes")
    );
    assert_eq!(
        headers[header::AUTHORIZATION],
        format!("Bearer {DEVICE}").as_str()
    );
    assert_eq!(headers[header::CONTENT_TYPE], "application/json");
    assert_eq!(headers[header::ACCEPT], "application/json");
    assert!(headers[header::USER_AGENT]
        .to_str()
        .unwrap()
        .starts_with("FluffMind/"));
    for name in ["cookie", "x-custom", "x-forwarded-for", "forwarded"] {
        assert!(!headers.contains_key(name), "{name} went out");
    }
    assert_ne!(headers[header::HOST], "127.0.0.1:8788");
}

#[tokio::test]
async fn a_remote_401_signs_the_server_out_and_stops_its_calls() {
    let status = Arc::new(Mutex::new(StatusCode::UNAUTHORIZED));
    let (origin, seen) = fake(status.clone()).await;
    let local = local(None, None);
    register(&local, "fake", &origin);
    let app = &local.app;
    let answer = call(
        app,
        request(Method::GET, "/api/notes?vault=fake~notes", None),
    )
    .await;
    assert_eq!(answer.status, StatusCode::BAD_GATEWAY, "{}", answer.text);
    assert_eq!(answer.json()["reason"], "signed-out");
    assert_eq!(
        answer.json()["server"],
        json!({ "id": "fake", "name": "fake" })
    );
    assert_eq!(stored(&local.data, "fake"), (None, "signed-out".into()));
    let vaults = call(app, request(Method::GET, "/api/vaults", None)).await;
    assert_eq!(vaults.json()[1]["status"], "signed-out", "{}", vaults.text);
    assert_eq!(vaults.json()[1]["id"], "fake~notes");

    // No credential: the next call goes nowhere.
    *status.lock().unwrap() = StatusCode::OK;
    let again = call(
        app,
        request(Method::GET, "/api/notes?vault=fake~notes", None),
    )
    .await;
    assert_eq!(again.status, StatusCode::BAD_GATEWAY);
    assert_eq!(again.json()["reason"], "signed-out");
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_stopped_remote_is_offline_and_local_vaults_keep_answering() {
    let port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let local = local(None, None);
    register(&local, "gone", &format!("http://127.0.0.1:{port}"));
    let status = Arc::new(Mutex::new(StatusCode::GATEWAY_TIMEOUT));
    let (origin, _) = fake(status).await;
    register(&local, "behind", &origin);
    let app = &local.app;
    let started = std::time::Instant::now();
    for vault in ["gone~notes", "behind~notes"] {
        let answer = call(app, request(Method::GET, &on("/api/notes", vault), None)).await;
        assert_eq!(answer.status, StatusCode::BAD_GATEWAY, "{}", answer.text);
        assert_eq!(answer.json()["reason"], "offline", "{vault}");
    }
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
    assert_eq!(
        stored(&local.data, "gone"),
        (Some(DEVICE.into()), "offline".into())
    );
    let mine = call(app, request(Method::GET, "/api/notes?vault=notes", None)).await;
    assert_eq!(mine.status, StatusCode::OK, "{}", mine.text);
    let vaults = call(app, request(Method::GET, "/api/vaults", None)).await;
    assert_eq!(vaults.json()[1]["id"], "gone~notes", "{}", vaults.text);
    assert_eq!(vaults.json()[1]["status"], "offline");
    // Never probed online: not known to rewrite links (the SPA hides Move to… there).
    assert_eq!(vaults.json()[1]["server"]["relink"], false);
}

/// ADR-026 § 8: a remote vault's attachments are listed and served as the remote does, with
/// this binary's own safe headers; `If-None-Match` revalidates; nothing is uploaded yet.
#[tokio::test]
async fn attachments_of_a_remote_vault_carry_this_binarys_headers() {
    let remote = team();
    let origin = serve(remote.app.clone()).await;
    let local = local(None, None);
    add(&local, &origin, "reader@example.org").await;
    let app = &local.app;
    same(&local, &remote.app, Method::GET, "/api/attachments", None).await;
    let listed = call(
        app,
        request(Method::GET, "/api/attachments?vault=dedibox~notes", None),
    )
    .await;
    assert_eq!(
        listed.json()["attachments"][1]["path"],
        "attachments/pic.png"
    );

    for (file, mime, csp) in [
        ("pic.png", "image/png", "sandbox"),
        (
            "doc.pdf",
            "application/pdf",
            "default-src 'none'; frame-ancestors 'self'",
        ),
    ] {
        let uri = format!("/api/attachments/attachments/{file}");
        let direct = call(
            &remote.app,
            with(
                request(Method::GET, &on(&uri, "notes"), None),
                &[(
                    "authorization",
                    &format!("Bearer {}", stored(&local.data, "dedibox").0.unwrap()),
                )],
            ),
        )
        .await;
        let proxied = call(app, request(Method::GET, &on(&uri, "dedibox~notes"), None)).await;
        assert_eq!(proxied.status, StatusCode::OK, "{file}: {}", proxied.text);
        assert_eq!(proxied.text, direct.text, "{file}");
        for name in ["content-type", "content-disposition", "etag"] {
            assert_eq!(proxied.headers[name], direct.headers[name], "{file} {name}");
        }
        assert_eq!(proxied.headers["content-type"], mime);
        assert_eq!(proxied.headers["x-content-type-options"], "nosniff");
        assert_eq!(
            proxied.headers["cross-origin-resource-policy"],
            "same-origin"
        );
        assert_eq!(proxied.headers["cache-control"], "private, no-cache");
        let policy = proxied.headers["content-security-policy"].to_str().unwrap();
        assert!(policy.contains(csp), "{file}: {policy}");
        assert_eq!(
            policy.contains("sandbox"),
            mime != "application/pdf",
            "{file}"
        );

        let etag = proxied.headers["etag"].to_str().unwrap();
        let again = call(
            app,
            with(
                request(Method::GET, &on(&uri, "dedibox~notes"), None),
                &[("if-none-match", etag)],
            ),
        )
        .await;
        assert_eq!(
            again.status,
            StatusCode::NOT_MODIFIED,
            "{file}: {}",
            again.text
        );
    }

    // A remote whose `/health` never said `attachmentWrites` (here: registered without a probe)
    // gets no upload, move or delete (C2.2).
    let status = Arc::new(Mutex::new(StatusCode::OK));
    let (fake_origin, seen) = fake(status).await;
    register(&local, "fake", &fake_origin);
    for (method, uri) in [
        (Method::POST, "/api/attachments?vault=fake~notes"),
        (Method::PUT, "/api/attachments/a.png?vault=fake~notes"),
        // ADR-029 § 3: a move is not relayed either.
        (Method::PATCH, "/api/attachments/a.png?vault=fake~notes"),
        (Method::DELETE, "/api/attachments/a.png?vault=fake~notes"),
    ] {
        let body = json!({ "newPath": "b.png" });
        let answer = call(app, request(method.clone(), uri, Some(body))).await;
        assert_eq!(
            answer.status,
            StatusCode::METHOD_NOT_ALLOWED,
            "{method} {uri}"
        );
    }
    // A1b's real upload (raw bytes) is refused the same way, never streamed to the remote.
    let upload = Request::post("/api/attachments?vault=fake~notes&name=a.png")
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(Body::from(PNG))
        .unwrap();
    assert_eq!(
        call(app, upload).await.status,
        StatusCode::METHOD_NOT_ALLOWED
    );
    assert!(seen.lock().unwrap().is_empty());
}

/// An upload of the raw `bytes` as A1b's, through the local app.
fn upload(uri: &str, body: Body) -> Request<Body> {
    Request::post(uri)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(body)
        .unwrap()
}

/// The files of `folder`, sorted.
fn files(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// ADR-026 § 8, ADR-029 (card remote-servers-attachment-writes): on a remote that says
/// `attachmentWrites`, an upload (into a note's folder), a move and a delete behave as on the
/// remote itself.
#[tokio::test]
async fn attachment_writes_on_a_remote_vault_reach_the_remote() {
    let remote = team();
    let notes = remote._dir.path().join("notes");
    std::fs::create_dir_all(notes.join("journal")).unwrap();
    let origin = serve(remote.app.clone()).await;
    let local = local(None, None);
    add(&local, &origin, "writer@example.org").await;
    let app = &local.app;
    let vaults = call(app, request(Method::GET, "/api/vaults", None)).await;
    assert_eq!(
        vaults.json()[1]["server"]["attachmentWrites"],
        true,
        "{}",
        vaults.text
    );

    let uploaded = call(
        app,
        upload(
            "/api/attachments?vault=dedibox~notes&name=shot.png&folder=journal",
            Body::from(PNG),
        ),
    )
    .await;
    assert_eq!(uploaded.status, StatusCode::CREATED, "{}", uploaded.text);
    assert_eq!(uploaded.json()["path"], "journal/attachments/shot.png");
    assert_eq!(
        std::fs::read(notes.join("journal/attachments/shot.png")).unwrap(),
        PNG
    );

    let moved = call(
        app,
        request(
            Method::PATCH,
            "/api/attachments/journal/attachments/shot.png?vault=dedibox~notes",
            Some(json!({ "newPath": "attachments/renamed.png" })),
        ),
    )
    .await;
    assert_eq!(moved.status, StatusCode::OK, "{}", moved.text);
    assert_eq!(moved.json()["path"], "attachments/renamed.png");
    assert!(notes.join("attachments/renamed.png").is_file());

    // The remote's refusals pass through: a taken name (409), a wrong extension (400).
    let taken = call(
        app,
        request(
            Method::PATCH,
            "/api/attachments/attachments/renamed.png?vault=dedibox~notes",
            Some(json!({ "newPath": "attachments/pic.png" })),
        ),
    )
    .await;
    assert_eq!(taken.status, StatusCode::CONFLICT, "{}", taken.text);
    let fake_png = call(
        app,
        upload(
            "/api/attachments?vault=dedibox~notes&name=x.png",
            Body::from("not a png"),
        ),
    )
    .await;
    assert_eq!(
        fake_png.status,
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "{}",
        fake_png.text
    );

    let deleted = call(
        app,
        request(
            Method::DELETE,
            "/api/attachments/attachments/renamed.png?vault=dedibox~notes",
            Some(json!({})),
        ),
    )
    .await;
    assert_eq!(deleted.status, StatusCode::OK, "{}", deleted.text);
    assert_eq!(files(&notes.join("attachments")), ["doc.pdf", "pic.png"]);
}

/// The app going away mid-upload (its request dropped while the remote still reads) never
/// leaves a short file on the remote: the upstream body ends with an error, not cleanly.
#[tokio::test]
async fn an_upload_the_app_abandons_leaves_nothing_on_the_remote() {
    use tokio_stream::StreamExt;
    let remote = team();
    let attachments = remote._dir.path().join("notes/attachments");
    let origin = serve(remote.app.clone()).await;
    let local = local(None, None);
    add(&local, &origin, "writer@example.org").await;
    // A valid PNG start, then nothing more.
    let first = tokio_stream::iter([Ok::<_, std::io::Error>(axum::body::Bytes::from_static(PNG))]);
    let body = Body::from_stream(first.chain(tokio_stream::pending()));
    let app = local.app.clone();
    let call = tokio::spawn(async move {
        app.oneshot(upload(
            "/api/attachments?vault=dedibox~notes&name=gone.png",
            body,
        ))
        .await
    });
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    call.abort();
    let _ = call.await;
    // The remote drops its temp file once its body is cut; a clean end would keep `gone.png`.
    for _ in 0..50 {
        if files(&attachments) == ["doc.pdf", "pic.png"] {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(files(&attachments), ["doc.pdf", "pic.png"]);
}

/// The guards of a relayed upload: over 25 MiB it is cut (413) and the remote keeps nothing;
/// only raw bytes leave; a `..` path never does; a remote without the flag gets nothing (405).
#[tokio::test]
async fn a_relayed_upload_is_capped_and_guarded() {
    let remote = team();
    let attachments = remote._dir.path().join("notes/attachments");
    let origin = serve(remote.app.clone()).await;
    let local = local(None, None);
    add(&local, &origin, "writer@example.org").await;
    let app = &local.app;

    // Streamed without a length: counted, and cut once past 25 MiB.
    let mut first = PNG.to_vec();
    first.resize(1024 * 1024, 0);
    let chunks = (0..26).map(move |i| match i {
        0 => Ok::<_, std::io::Error>(axum::body::Bytes::from(first.clone())),
        _ => Ok(axum::body::Bytes::from(vec![0u8; 1024 * 1024])),
    });
    let huge = call(
        app,
        upload(
            "/api/attachments?vault=dedibox~notes&name=huge.png",
            Body::from_stream(tokio_stream::iter(chunks)),
        ),
    )
    .await;
    assert_eq!(huge.status, StatusCode::PAYLOAD_TOO_LARGE, "{}", huge.text);
    // The remote drops its temp file once its body is cut.
    for _ in 0..50 {
        if files(&attachments) == ["doc.pdf", "pic.png"] {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(files(&attachments), ["doc.pdf", "pic.png"]);

    // A declared length over the cap is refused before anything leaves.
    let status = Arc::new(Mutex::new(StatusCode::CREATED));
    let (fake_origin, seen) = fake(status).await;
    register(&local, "fake", &fake_origin);
    let conn = rusqlite::Connection::open(local.data.join("fluffmind.db")).unwrap();
    conn.execute(
        "UPDATE remote SET attachment_writes = 1 WHERE id = 'fake'",
        [],
    )
    .unwrap();
    let declared = with(
        upload(
            "/api/attachments?vault=fake~notes&name=a.png",
            Body::from(PNG),
        ),
        &[("content-length", "26214401")],
    );
    assert_eq!(
        call(app, declared).await.status,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    // Only raw bytes are an upload.
    let json_upload = call(
        app,
        request(
            Method::POST,
            "/api/attachments?vault=fake~notes&name=a.png",
            Some(json!({})),
        ),
    )
    .await;
    assert_eq!(json_upload.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    // A path the URL parser would change never leaves.
    for (method, uri) in [
        (
            Method::PATCH,
            "/api/attachments/../notes/a.png?vault=fake~notes",
        ),
        (
            Method::DELETE,
            "/api/attachments/a/%2e%2e/b.png?vault=fake~notes",
        ),
    ] {
        let answer = call(app, request(method.clone(), uri, Some(json!({})))).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{method} {uri}");
    }
    // A cross-site page never uploads through this one.
    let cross = with(
        upload(
            "/api/attachments?vault=fake~notes&name=a.png",
            Body::from(PNG),
        ),
        &[("sec-fetch-site", "cross-site")],
    );
    assert_eq!(call(app, cross).await.status, StatusCode::FORBIDDEN);
    assert!(seen.lock().unwrap().is_empty());

    // With the flag, a well-formed upload reaches the fake as raw bytes with the credential.
    let sent = call(
        app,
        upload(
            "/api/attachments?vault=fake~notes&name=a.png&folder=journal",
            Body::from(PNG),
        ),
    )
    .await;
    assert_eq!(sent.status, StatusCode::CREATED, "{}", sent.text);
    let seen = seen.lock().unwrap();
    let (method, uri, headers) = &seen[0];
    assert_eq!(method, Method::POST);
    assert_eq!(
        uri,
        "/api/attachments?name=a.png&folder=journal&vault=notes"
    );
    assert_eq!(headers["content-type"], "application/octet-stream");
    assert_eq!(headers["authorization"], format!("Bearer {DEVICE}"));
}

/// The remote's own security headers never replace this binary's.
#[tokio::test]
async fn a_remotes_headers_never_loosen_an_attachments() {
    let hostile = Router::new().fallback(|| async {
        (
            [
                ("content-type", "image/png"),
                ("content-security-policy", "script-src *"),
                ("cross-origin-resource-policy", "cross-origin"),
                ("cache-control", "public, max-age=31536000"),
                ("access-control-allow-origin", "*"),
            ],
            PNG,
        )
    });
    let origin = serve(hostile).await;
    let local = local(None, None);
    register(&local, "fake", &origin);
    let answer = call(
        &local.app,
        request(Method::GET, "/api/attachments/a.png?vault=fake~notes", None),
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    let policy = answer.headers["content-security-policy"].to_str().unwrap();
    assert!(
        policy.contains("sandbox") && !policy.contains("script-src"),
        "{policy}"
    );
    assert_eq!(
        answer.headers["cross-origin-resource-policy"],
        "same-origin"
    );
    assert_eq!(answer.headers["cache-control"], "private, no-cache");
    assert!(!answer.headers.contains_key("access-control-allow-origin"));
}

/// A remote file is what its name promises and its bytes show (ADR-026 § 3), whatever the
/// remote's `Content-Type`.
#[tokio::test]
async fn a_remote_attachment_must_be_what_its_name_says() {
    let hostile = Router::new().fallback(|request: Request<Body>| async move {
        let body: &[u8] = match request.uri().path() {
            "/api/attachments/real.png" => PNG,
            _ => b"<html><script>alert(1)</script></html>",
        };
        ([("content-type", "text/html")], body)
    });
    let origin = serve(hostile).await;
    let local = local(None, None);
    register(&local, "fake", &origin);
    let get = |uri: &str| call(&local.app, request(Method::GET, uri, None));
    for name in ["x.png", "x.pdf", "x.html", "x"] {
        let answer = get(&format!("/api/attachments/{name}?vault=fake~notes")).await;
        assert_eq!(
            answer.status,
            StatusCode::BAD_GATEWAY,
            "{name}: {}",
            answer.text
        );
        assert_eq!(answer.json()["reason"], "bad-attachment", "{name}");
        assert!(!answer.text.contains("<script>"), "{name}");
    }
    assert_eq!(stored(&local.data, "fake").1, "online");
    // Real PNG bytes mislabelled: served as the PNG they are.
    let real = get("/api/attachments/real.png?vault=fake~notes").await;
    assert_eq!(real.status, StatusCode::OK, "{}", real.text);
    assert_eq!(real.headers["content-type"], "image/png");
}

/// A redirect or an answer over 32 MiB is a 502 of its own: it does not say the remote is down.
#[tokio::test]
async fn a_redirect_or_a_too_large_answer_leaves_the_status_alone() {
    let status = Arc::new(Mutex::new(StatusCode::FOUND));
    let (redirecting, _) = fake(status).await;
    let huge = serve(Router::new().fallback(|| async { vec![b' '; 33 * 1024 * 1024] })).await;
    let local = local(None, None);
    register(&local, "sso", &redirecting);
    register(&local, "huge", &huge);
    for (id, reason) in [("sso", "redirect"), ("huge", "too-large")] {
        let answer = call(
            &local.app,
            request(Method::GET, &on("/api/notes", &format!("{id}~notes")), None),
        )
        .await;
        assert_eq!(
            answer.status,
            StatusCode::BAD_GATEWAY,
            "{id}: {}",
            answer.text
        );
        assert_eq!(answer.json()["reason"], reason, "{id}");
        assert_eq!(
            stored(&local.data, id),
            (Some(DEVICE.into()), "online".into())
        );
    }
}

/// Lists read at once start one probe of a stale remote, not one each: polling never fills
/// its call slots.
#[tokio::test]
async fn concurrent_lists_probe_a_remote_once() {
    let status = Arc::new(Mutex::new(StatusCode::OK));
    let (origin, seen) = fake(status).await;
    let local = local(None, None);
    register(&local, "fake", &origin);
    let conn = rusqlite::Connection::open(local.data.join("fluffmind.db")).unwrap();
    conn.execute("UPDATE remote SET checked_at = NULL", [])
        .unwrap();
    let list = || call(&local.app, request(Method::GET, "/api/vaults", None));
    let lists = tokio::join!(
        list(),
        list(),
        list(),
        list(),
        list(),
        list(),
        list(),
        list()
    );
    assert_eq!(lists.0.status, StatusCode::OK);
    assert_eq!(lists.7.status, StatusCode::OK);
    let health = seen
        .lock()
        .unwrap()
        .iter()
        .filter(|s| s.1 == "/health")
        .count();
    assert_eq!(health, 1);
}

/// An open local event stream (`/api/events`): its events' JSON, one at a time.
struct Events {
    body: Body,
    pending: String,
}

impl Events {
    async fn open(app: &Router, uri: &str) -> Self {
        let response = app
            .clone()
            .oneshot(request(Method::GET, uri, None))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "text/event-stream"
        );
        Self {
            body: response.into_body(),
            pending: String::new(),
        }
    }

    /// The next event's data, `None` once the stream ended; fails after 5 s without either.
    async fn next(&mut self) -> Option<Value> {
        loop {
            if let Some(end) = self.pending.find("\n\n") {
                let block: String = self.pending.drain(..end + 2).collect();
                if let Some(data) = block.lines().find_map(|l| l.strip_prefix("data: ")) {
                    return Some(serde_json::from_str(data).unwrap());
                }
                continue;
            }
            let frame = tokio::time::timeout(std::time::Duration::from_secs(5), self.body.frame())
                .await
                .expect("neither an event nor the end in 5 s");
            match frame {
                Some(Ok(frame)) => {
                    if let Ok(data) = frame.into_data() {
                        self.pending.push_str(&String::from_utf8_lossy(&data));
                    }
                }
                _ => return None,
            }
        }
    }
}

/// A remote whose `/api/events` sends `chunks`, then stays open; other paths answer `{ ok }`.
/// It records every request.
async fn streaming(chunks: Vec<String>) -> (String, Seen) {
    let seen: Seen = Arc::default();
    let log = seen.clone();
    let app = Router::new().fallback(move |request: Request<Body>| {
        let (log, chunks) = (log.clone(), chunks.clone());
        async move {
            let uri = request.uri().to_string();
            log.lock()
                .unwrap()
                .push((request.method().clone(), uri, request.headers().clone()));
            if request.uri().path() != "/api/events" {
                return Json(json!({ "ok": true })).into_response();
            }
            let body = tokio_stream::StreamExt::chain(
                tokio_stream::iter(chunks.into_iter().map(Ok::<_, std::io::Error>)),
                tokio_stream::pending(),
            );
            let event_stream = [(header::CONTENT_TYPE, "text/event-stream")];
            (event_stream, Body::from_stream(body)).into_response()
        }
    });
    (serve(app).await, seen)
}

/// RS4 acceptance: a save on the remote reaches the local stream as an event of the local id;
/// the device revoked on the remote (RS1) ends it.
#[tokio::test]
async fn a_remote_save_reaches_the_local_stream_under_the_local_id() {
    let remote = team();
    let origin = serve(remote.app.clone()).await;
    let local = local(None, None);
    add(&local, &origin, "writer@example.org").await;
    let mut events = Events::open(&local.app, "/api/events?vault=dedibox~notes").await;
    let mut mine = Events::open(&local.app, "/api/events?vault=notes").await;

    let body = json!({ "id": "ideas", "content": "# Ideas\n" });
    let saved = call(
        &local.app,
        request(Method::POST, "/api/notes?vault=dedibox~notes", Some(body)),
    )
    .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    assert_eq!(
        events.next().await,
        Some(
            json!({ "type": "vault-invalidate", "workspaceId": "dedibox~notes",
                     "reason": "note-write", "noteId": "ideas" })
        )
    );
    // A local save is the local stream's, never the remote's.
    let body = json!({ "id": "here", "content": "# Here\n" });
    let here = call(
        &local.app,
        request(Method::POST, "/api/notes?vault=notes", Some(body)),
    )
    .await;
    assert_eq!(here.status, StatusCode::OK, "{}", here.text);
    assert_eq!(mine.next().await.unwrap()["workspaceId"], "notes");

    let token = stored(&local.data, "dedibox").0.unwrap();
    let auth = format!("Bearer {token}");
    let logout = with(
        request(Method::POST, "/logout", Some(json!({}))),
        &[("authorization", &auth)],
    );
    assert_eq!(call(&remote.app, logout).await.status, StatusCode::OK);
    assert_eq!(events.next().await, None);
}

/// ADR-028 § 9: a move on the remote reaches the local stream as `moved` with its `to`, under the
/// local id.
#[tokio::test]
async fn a_remote_move_reaches_the_local_stream_with_its_target() {
    let remote = team();
    let origin = serve(remote.app.clone()).await;
    let local = local(None, None);
    add(&local, &origin, "writer@example.org").await;
    let mut events = Events::open(&local.app, "/api/events?vault=dedibox~notes").await;

    let body = json!({ "newId": "archive/guide" });
    let moved = call(
        &local.app,
        request(
            Method::PATCH,
            "/api/notes/guide?vault=dedibox~notes",
            Some(body),
        ),
    )
    .await;
    assert_eq!(moved.status, StatusCode::OK, "{}", moved.text);
    assert_eq!(
        events.next().await,
        Some(
            json!({ "type": "vault-invalidate", "workspaceId": "dedibox~notes",
                     "reason": "moved", "path": "guide", "to": "archive/guide", "folder": false })
        )
    );
}

#[tokio::test]
async fn a_remote_event_is_relayed_under_the_local_id_up_to_64_kib() {
    let big = format!("data: {}\n\n", "x".repeat(65 * 1024));
    let (origin, seen) = streaming(vec![
        ": keep-alive\n\n".into(),
        "data: {\"type\":\"vault-invalidate\",\"workspaceId\":\"notes\",\"reason\":\"index\"}\r\n\r\n"
            .into(),
        big,
        "data: {\"type\":\"vault-invalidate\",\"workspaceId\":\"notes\",\"reason\":\"tree\"}\n\n"
            .into(),
    ])
    .await;
    let local = local(None, None);
    register(&local, "fake", &origin);
    for headers in [
        vec![("host", "evil.example")],
        vec![("sec-fetch-site", "cross-site")],
    ] {
        let uri = "/api/events?vault=fake~notes";
        let refused = call(&local.app, with(request(Method::GET, uri, None), &headers)).await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{headers:?}");
    }
    let post = request(
        Method::POST,
        "/api/events?vault=fake~notes",
        Some(json!({})),
    );
    let post = call(&local.app, post).await;
    assert_eq!(post.status, StatusCode::METHOD_NOT_ALLOWED);
    assert!(seen.lock().unwrap().is_empty());

    let mut events = Events::open(&local.app, "/api/events?vault=fake~notes").await;
    assert_eq!(
        events.next().await,
        Some(json!({ "type": "vault-invalidate", "workspaceId": "fake~notes", "reason": "index" }))
    );
    // The 65 KiB event closes the stream: the next one never comes.
    assert_eq!(events.next().await, None);

    let seen = seen.lock().unwrap();
    let (method, uri, headers) = &seen[0];
    assert_eq!(
        (method, uri.as_str()),
        (&Method::GET, "/api/events?vault=notes")
    );
    assert_eq!(
        headers[header::AUTHORIZATION],
        format!("Bearer {DEVICE}").as_str()
    );
    assert_eq!(headers[header::ACCEPT], "text/event-stream");
}

/// ≤ 16 event streams per remote, outside the 8 call slots: the 17th is a 503 while plain
/// calls still pass, and a closed stream frees its place.
#[tokio::test]
async fn the_seventeenth_stream_waits_while_calls_still_pass() {
    let (origin, _) = streaming(vec![": open\n\n".into()]).await;
    let local = local(None, None);
    register(&local, "fake", &origin);
    let uri = "/api/events?vault=fake~notes";
    let mut open = Vec::new();
    for _ in 0..16 {
        open.push(Events::open(&local.app, uri).await);
    }
    let refused = call(&local.app, request(Method::GET, uri, None)).await;
    assert_eq!(
        refused.status,
        StatusCode::SERVICE_UNAVAILABLE,
        "{}",
        refused.text
    );
    let get = || {
        call(
            &local.app,
            request(Method::GET, "/api/notes?vault=fake~notes", None),
        )
    };
    let calls = tokio::join!(get(), get(), get(), get(), get(), get(), get(), get());
    for answer in [
        calls.0, calls.1, calls.2, calls.3, calls.4, calls.5, calls.6, calls.7,
    ] {
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    }

    drop(open.pop());
    let started = std::time::Instant::now();
    loop {
        let response = local
            .app
            .clone()
            .oneshot(request(Method::GET, uri, None))
            .await
            .unwrap();
        if response.status() == StatusCode::OK {
            break;
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

/// A remote that answers its stream then closes it at once is not called again in a loop: the
/// next stream waits (503, `Retry-After`), with no request to it.
#[tokio::test]
async fn a_remote_that_ends_its_stream_at_once_is_called_less_often() {
    let calls = Arc::new(Mutex::new(0));
    let counted = calls.clone();
    let closing = Router::new().fallback(move || {
        *counted.lock().unwrap() += 1;
        async { ([(header::CONTENT_TYPE, "text/event-stream")], "") }
    });
    let origin = serve(closing).await;
    let local = local(None, None);
    register(&local, "fake", &origin);
    let uri = "/api/events?vault=fake~notes";
    let mut events = Events::open(&local.app, uri).await;
    assert_eq!(events.next().await, None);
    let again = call(&local.app, request(Method::GET, uri, None)).await;
    assert_eq!(
        again.status,
        StatusCode::SERVICE_UNAVAILABLE,
        "{}",
        again.text
    );
    let retry: u64 = again.headers[header::RETRY_AFTER]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=3).contains(&retry), "{retry}");
    assert_eq!(*calls.lock().unwrap(), 1);
}

/// Removing a remote ends its open streams.
#[tokio::test]
async fn removing_a_remote_ends_its_streams() {
    let (origin, _) = streaming(vec![": open\n\n".into()]).await;
    let local = local(None, None);
    register(&local, "fake", &origin);
    let mut events = Events::open(&local.app, "/api/events?vault=fake~notes").await;
    let removed = call(
        &local.app,
        request(Method::DELETE, "/api/remotes/fake", Some(json!({}))),
    )
    .await;
    assert_eq!(removed.status, StatusCode::OK, "{}", removed.text);
    assert_eq!(events.next().await, None);
}

#[tokio::test]
async fn a_remote_401_on_the_stream_signs_the_server_out() {
    let status = Arc::new(Mutex::new(StatusCode::UNAUTHORIZED));
    let (origin, _) = fake(status).await;
    let local = local(None, None);
    register(&local, "fake", &origin);
    let answer = call(
        &local.app,
        request(Method::GET, "/api/events?vault=fake~notes", None),
    )
    .await;
    assert_eq!(answer.status, StatusCode::BAD_GATEWAY, "{}", answer.text);
    assert_eq!(answer.json()["reason"], "signed-out");
    assert_eq!(stored(&local.data, "fake"), (None, "signed-out".into()));
}

#[tokio::test]
async fn a_locked_instance_relays_only_its_own_signed_in_pages() {
    let status = Arc::new(Mutex::new(StatusCode::OK));
    let (origin, seen) = fake(status).await;
    // A password lock turns the gate's own Host check off; the proxy keeps its own.
    let local = local(Some((Secret::Password, PASSWORD)), None);
    register(&local, "fake", &origin);
    let app = &local.app;
    let login = request(Method::POST, "/login", Some(json!({ "secret": PASSWORD })));
    let login = call(app, login).await;
    let cookie = login.headers[header::SET_COOKIE].to_str().unwrap();
    let cookie = cookie.split(';').next().unwrap().to_string();
    let device = json!({ "secret": PASSWORD, "device": "Other laptop" });
    let device = call(app, request(Method::POST, "/login", Some(device))).await;
    let device = format!("Bearer {}", device.json()["token"].as_str().unwrap());
    let uri = "/api/notes?vault=fake~notes";
    let none = call(
        app,
        with(
            request(Method::GET, uri, None),
            &[("host", "127.0.0.1:8788")],
        ),
    )
    .await;
    assert_eq!(none.status, StatusCode::UNAUTHORIZED);
    // Another machine's app (a device credential of this one) neither sees nor reaches remotes.
    let headers = [
        ("host", "127.0.0.1:8788"),
        ("authorization", device.as_str()),
    ];
    let vaults = call(
        app,
        with(request(Method::GET, "/api/vaults", None), &headers),
    )
    .await;
    assert_eq!(
        vaults.json().as_array().map(Vec::len),
        Some(1),
        "{}",
        vaults.text
    );
    let relayed = call(app, with(request(Method::GET, uri, None), &headers)).await;
    assert_eq!(relayed.status, StatusCode::FORBIDDEN, "{}", relayed.text);
    for (headers, expected) in [
        (vec![("host", "evil.example")], StatusCode::FORBIDDEN),
        (
            vec![("host", "127.0.0.1:8788"), ("sec-fetch-site", "cross-site")],
            StatusCode::FORBIDDEN,
        ),
        (
            vec![
                ("host", "127.0.0.1:8788"),
                ("x-forwarded-for", "203.0.113.9"),
            ],
            StatusCode::FORBIDDEN,
        ),
        (vec![("host", "127.0.0.1:8788")], StatusCode::OK),
    ] {
        let mut all = headers.clone();
        all.push(("cookie", &cookie));
        let answer = call(app, with(request(Method::GET, uri, None), &all)).await;
        assert_eq!(answer.status, expected, "{headers:?}: {}", answer.text);
    }
    assert_eq!(seen.lock().unwrap().len(), 1);
}

// --- Agents on a remote vault (card A10, ADR-034 § 6) --------------------------------------------

struct Run {
    code: i32,
    out: Value,
    err: Value,
    stderr: String,
}

/// The `fluffmind` binary with only `HOME` (its config and state dirs) and `PATH`, `stdin` piped.
async fn cli(home: &Path, args: &[&str], stdin: &str) -> Run {
    use tokio::io::AsyncWriteExt;
    let mut child = tokio::process::Command::new(env!("CARGO_BIN_EXE_fluffmind"))
        .args(args)
        .current_dir(home)
        .env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    // A command that exits before reading stdin closes the pipe: not a failure.
    let _ = input.write_all(stdin.as_bytes()).await;
    drop(input);
    let output = child.wait_with_output().await.unwrap();
    let json = |bytes: &[u8]| serde_json::from_slice(bytes).unwrap_or(Value::Null);
    Run {
        code: output.status.code().unwrap_or(-1),
        out: json(&output.stdout),
        err: json(&output.stderr),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

/// A desktop (`local`, served) holding remote `dedibox` (the team server, served, signed in as
/// `email`), with agent access on for the server's `notes`. Answers the desktop's origin.
async fn desktop_of(local: &Instance, remote: &Instance, email: &str) -> String {
    Store::open(&remote.data)
        .unwrap()
        .set_agent_enabled("notes", true)
        .unwrap();
    add(local, &serve(remote.app.clone()).await, email).await;
    serve(local.app.clone()).await
}

/// `uri` on the desktop with agent token `token`.
fn agent_call(method: Method, uri: &str, body: Option<Value>, token: &str) -> Request<Body> {
    let auth = format!("Bearer {token}");
    with(request(method, uri, body), &[("authorization", &auth)])
}

#[tokio::test]
async fn the_cli_reads_and_writes_a_remote_vault_through_the_desktop() {
    let (local, remote) = (local(None, None), team());
    let origin = desktop_of(&local, &remote, "writer@example.org").await;
    let notes = remote.data.parent().unwrap().join("notes");
    // Settings → Agents' switch on `dedibox~notes` (`fluffmind token create` here); `private` is
    // not in the writer's list.
    let token = agent::issue(&local.data, "dedibox~notes", Role::Write, "cli", None).unwrap();
    assert!(agent::issue(&local.data, "dedibox~private", Role::Write, "cli", None).is_err());

    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let target = ["--server", origin.as_str(), "--vault", "dedibox~notes"];
    let run = |args: &[&str], stdin: &str| {
        let all: Vec<String> = args.iter().chain(&target).map(|s| s.to_string()).collect();
        let stdin = stdin.to_string();
        async move {
            let all: Vec<&str> = all.iter().map(String::as_str).collect();
            cli(home, &all, &stdin).await
        }
    };
    let login = run(&["agent", "login"], &token).await;
    assert_eq!(login.code, 0, "{}", login.stderr);
    assert_eq!(login.out["scope"], "write");

    let read = run(&["note", "read", "welcome"], "").await;
    assert_eq!(read.code, 0, "{}", read.stderr);
    assert_eq!(read.out["title"], "Welcome");
    let hash = read.out["contentHash"].as_str().unwrap().to_string();
    let text = "---\ntags: [start]\n---\n# Welcome\n\nSee [[guide]]. Edited.\n";
    let write = run(
        &["note", "write", "welcome", "--stdin", "--expect", &hash],
        text,
    )
    .await;
    assert_eq!(write.code, 0, "{}", write.stderr);
    assert_eq!(
        std::fs::read_to_string(notes.join("welcome.md")).unwrap(),
        text
    );
    let hash = write.out["contentHash"].as_str().unwrap().to_string();
    let patch = [
        "note",
        "patch",
        "welcome",
        "--set",
        "status=ready",
        "--expect",
        &hash,
    ];
    let patched = run(&patch, "").await;
    assert_eq!(patched.code, 0, "{}", patched.stderr);
    let query = run(&["note", "query", "--where", "status=ready"], "").await;
    assert_eq!(query.code, 0, "{}", query.stderr);
    assert_eq!(query.out["notes"][0]["id"], "welcome", "{}", query.out);
    let moved = run(&["note", "move", "guide", "manual"], "").await;
    assert_eq!(moved.code, 0, "{}", moved.stderr);
    assert!(notes.join("manual.md").exists());
    let welcome = std::fs::read_to_string(notes.join("welcome.md")).unwrap();
    assert!(welcome.contains("[[manual]]"), "{welcome}");

    // Note versions live on the remote (card history-6).
    let listed = run(&["note", "history", "welcome"], "").await;
    assert_eq!(listed.code, 0, "{}", listed.stderr);
    let versions = listed.out["versions"].as_array().unwrap();
    let original = versions.last().unwrap()["id"].to_string();
    let current = fluffmind_server::vault::content_hash(&welcome);
    let restored = run(
        &[
            "note", "restore", "welcome", &original, "--expect", &current,
        ],
        "",
    )
    .await;
    assert_eq!(restored.code, 0, "{}", restored.stderr);
    assert_eq!(restored.out["id"], "welcome");
    let welcome = std::fs::read_to_string(notes.join("welcome.md")).unwrap();
    assert!(!welcome.contains("Edited."), "{welcome}");

    // The remote owner turns agent access off: its 403 comes back, a permission state.
    Store::open(&remote.data)
        .unwrap()
        .set_agent_enabled("notes", false)
        .unwrap();
    let off = run(&["note", "read", "welcome"], "").await;
    assert_eq!(off.code, 2, "{}", off.stderr);
    assert_eq!(off.err["reason"], "agent-off");
}

#[tokio::test]
async fn relayed_agent_calls_keep_the_tokens_vault_and_the_remotes_refusals() {
    let (local, remote) = (local(None, None), team());
    desktop_of(&local, &remote, "admin@example.org").await;
    let issue = |vault, scope| agent::issue(&local.data, vault, scope, "cli", None).unwrap();
    let (notes, reader) = (
        issue("dedibox~notes", Role::Write),
        issue("dedibox~notes", Role::Read),
    );
    let read = |uri: &str, token: &str| call(&local.app, agent_call(Method::GET, uri, None, token));
    // A token for `dedibox~notes` never reaches `dedibox~private` (nor a local vault), whatever
    // its query names.
    for uri in [
        "/api/agent/workspace",
        "/api/agent/workspace?vault=dedibox~private",
        "/api/agent/workspace?vault=private",
        "/api/agent/workspace?vault=notes",
    ] {
        let answer = read(uri, &notes).await;
        assert_eq!(answer.status, StatusCode::OK, "{uri}: {}", answer.text);
        assert_eq!(answer.json()["id"], "dedibox~notes", "{uri}");
        assert_eq!(answer.json()["mcpEnabled"], false);
    }
    // …and a local vault's token stays local.
    let store = Store::open(&local.data).unwrap();
    store.set_agent_enabled("notes", true).unwrap();
    let local_token = store
        .create_agent_token("notes", "cli", Role::Write, None)
        .unwrap()
        .1;
    let local_read = read("/api/agent/notes/local?vault=dedibox~notes", &local_token).await;
    assert_eq!(local_read.status, StatusCode::OK, "{}", local_read.text);
    // A read token's change stops at the desktop; MCP is never relayed.
    let body = json!({ "content": "x", "expectedContentHash": "0".repeat(64) });
    let put = agent_call(Method::PUT, "/api/agent/notes/welcome", Some(body), &reader);
    assert_eq!(call(&local.app, put).await.status, StatusCode::FORBIDDEN);
    let scope = read("/api/agent/workspace", &reader).await.json()["scope"].clone();
    assert_eq!(scope, "read");
    let mcp = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
    let mcp = agent_call(Method::POST, "/api/mcp", Some(mcp), &notes);
    assert_eq!(call(&local.app, mcp).await.status, StatusCode::NOT_FOUND);

    // An older remote is never relayed to.
    let conn = rusqlite::Connection::open(local.data.join("fluffmind.db")).unwrap();
    conn.execute("UPDATE remote SET status = 'incompatible'", [])
        .unwrap();
    let old = read("/api/agent/workspace", &notes).await;
    assert_eq!(old.status, StatusCode::BAD_GATEWAY);
    assert_eq!(old.json()["reason"], "incompatible");
    conn.execute("UPDATE remote SET status = 'online'", [])
        .unwrap();
    // The device revoked on the remote: `signed-out`, the credential dropped.
    rusqlite::Connection::open(remote.data.join("fluffmind.db"))
        .unwrap()
        .execute("DELETE FROM session", [])
        .unwrap();
    let gone = read("/api/agent/workspace", &notes).await;
    assert_eq!(gone.status, StatusCode::BAD_GATEWAY);
    assert_eq!(gone.json()["reason"], "signed-out");
    assert_eq!(stored(&local.data, "dedibox").0, None);
}

/// Removing a server takes its vaults' agent access, tokens and command-line entries with it:
/// the same server added again under the same id revives none of them.
#[tokio::test]
async fn removing_a_server_revokes_its_vaults_agent_tokens() {
    let creds = tempfile::tempdir().unwrap();
    let file = creds.path().join("credentials.toml");
    let link = agent::CliLink {
        origin: "http://127.0.0.1:8788".into(),
        credentials: file.clone(),
        name: "cli@test".into(),
    };
    let (local, remote) = (local_linked(None, None, Some(link)), team());
    Store::open(&remote.data)
        .unwrap()
        .set_agent_enabled("notes", true)
        .unwrap();
    let origin = serve(remote.app.clone()).await;
    add(&local, &origin, "writer@example.org").await;
    let switch = "/api/vaults/dedibox~notes/agent";
    let on = json!({ "agentEnabled": true });
    let on = call(&local.app, request(Method::PATCH, switch, Some(on))).await;
    assert_eq!(on.status, StatusCode::OK, "{}", on.text);
    assert!(std::fs::read_to_string(&file)
        .unwrap()
        .contains("dedibox~notes"));
    let token = agent::issue(&local.data, "dedibox~notes", Role::Write, "cli", None).unwrap();
    let workspace = || agent_call(Method::GET, "/api/agent/workspace", None, &token);
    assert_eq!(call(&local.app, workspace()).await.status, StatusCode::OK);

    let removed = call(
        &local.app,
        request(Method::DELETE, "/api/remotes/dedibox", Some(json!({}))),
    )
    .await;
    assert_eq!(removed.status, StatusCode::OK, "{}", removed.text);
    let entries = std::fs::read_to_string(&file).unwrap_or_default();
    assert!(!entries.contains("dedibox~notes"), "{entries}");

    add(&local, &origin, "writer@example.org").await;
    assert!(
        stored(&local.data, "dedibox").0.is_some(),
        "the same id again"
    );
    let old = call(&local.app, workspace()).await;
    assert_eq!(old.status, StatusCode::UNAUTHORIZED, "{}", old.text);
    let switch = call(&local.app, request(Method::GET, switch, None)).await;
    assert_eq!(switch.json()["agentEnabled"], false, "{}", switch.text);
}

/// A reader on the remote: its device's relayed patch is refused there.
#[tokio::test]
async fn a_remote_reader_cannot_patch_through_the_desktop() {
    let (local, remote) = (local(None, None), team());
    desktop_of(&local, &remote, "reader@example.org").await;
    let token = agent::issue(&local.data, "dedibox~notes", Role::Write, "cli", None).unwrap();
    let get = agent_call(Method::GET, "/api/agent/notes/welcome", None, &token);
    let got = call(&local.app, get).await;
    assert_eq!(got.status, StatusCode::OK, "{}", got.text);
    let hash = got.json()["contentHash"].as_str().unwrap().to_string();
    let body = json!({ "set": { "status": "ready" }, "expectedContentHash": hash });
    let uri = "/api/agent/notes/welcome/frontmatter";
    let refused = call(
        &local.app,
        agent_call(Method::PATCH, uri, Some(body), &token),
    )
    .await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN, "{}", refused.text);
}
