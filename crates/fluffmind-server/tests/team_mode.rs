//! Team mode (PLAN-043 R5a): accounts, per-vault roles, invitation links, the per-vault
//! event filter, and admin edits of the vault entries in `fluffmind.toml`.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use fluffmind_server::auth::{hash_secret, Store};
use fluffmind_server::config::load_entries;
use fluffmind_server::server::{router, Config};
use fluffmind_server::service::{AgentService, Cmd, Os, Paths, Program, Runner, Setup};
use fluffmind_server::team::{bootstrap_admin, Role, Subject};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use sha2::Digest;
use tower::ServiceExt;

const PASSWORD: &str = "correct horse battery";
const TOML: &str = "# team instance\n[auth]\nmode = \"users\"\n\n[modules]\nenabled = [\"test\"]\n\n[[vaults]]\nid = \"handbook\" # the team's notes\npath = \"../vaults/handbook\"\n\n[[vaults]]\nid = \"archive\"\npath = \"../vaults/archive\"\n";

struct Fixture {
    root: tempfile::TempDir,
    data: PathBuf,
    app: Router,
    /// Account ids by short name: admin, reader, writer, owner, outsider.
    ids: HashMap<&'static str, i64>,
    writers: i64,
}

fn email(who: &str) -> String {
    format!("{who}@example.org")
}

/// Two vaults; `reader` reads handbook (own grant), `writer` writes it (through the team
/// Writers), `owner` owns it, `outsider` has no grant, `admin` is the first admin.
fn team() -> Fixture {
    team_with(None)
}

fn team_with(token: Option<&str>) -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    for (vault, note) in [("handbook", "welcome"), ("archive", "old")] {
        let dir = root.path().join("vaults").join(vault);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{note}.md")), format!("# {note}\n")).unwrap();
        std::fs::write(dir.join("pic.png"), b"\x89PNG\r\n\x1a\n").unwrap();
        std::fs::write(dir.join("page.html"), "<p>page</p>").unwrap();
    }
    let templates = root.path().join("vaults/handbook/templates");
    std::fs::create_dir_all(&templates).unwrap();
    std::fs::write(templates.join("a.md"), "# {{title}}\n").unwrap();
    let spa = root.path().join("spa");
    std::fs::create_dir_all(&spa).unwrap();
    std::fs::write(spa.join("200.html"), "<div id=__nuxt>the app</div>").unwrap();
    std::fs::write(spa.join("icon-192.png"), "png").unwrap();
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("fluffmind.toml"), TOML).unwrap();

    bootstrap_admin(&data, Some(&email("admin")), Some(PASSWORD)).unwrap();
    let store = Store::open(&data).unwrap();
    let hash = hash_secret(PASSWORD).unwrap();
    let mut ids = HashMap::from([("admin", 1)]);
    for who in ["reader", "writer", "owner", "outsider"] {
        let id = store
            .create_user(&email(who), who, Some(&hash), false)
            .unwrap();
        ids.insert(who, id);
    }
    let writers = store.create_team("Writers").unwrap();
    store.add_member(writers, ids["writer"]).unwrap();
    store
        .set_grant("handbook", Subject::User(ids["reader"]), Role::Read)
        .unwrap();
    store
        .set_grant("handbook", Subject::Team(writers), Role::Write)
        .unwrap();
    store
        .set_grant("handbook", Subject::User(ids["owner"]), Role::Owner)
        .unwrap();

    let app = router(Config {
        vaults: load_entries(&data).unwrap(),
        users: true,
        data_dir: Some(data.clone()),
        editable_vaults: true,
        spa_dir: Some(spa),
        token: token.map(str::to_string),
        test_module: true,
        // Card A5: given, as `serve` gives it on a desktop; team mode never offers it.
        agent_service: Some(agent_service(root.path())),
        // Card A8: given too; its link would be `<root>/bin/fluffmind`.
        cli_path: Some(fluffmind_server::cli_path::CliPath {
            binary: root.path().join("fluffmind"),
            folder: root.path().join("bin"),
            path: None,
        }),
        ..Default::default()
    })
    .unwrap();
    Fixture {
        root,
        data,
        app,
        ids,
        writers,
    }
}

/// An agent service whose OS must never be called; its plist would be `<root>/agent.plist`.
fn agent_service(root: &std::path::Path) -> std::sync::Arc<AgentService> {
    struct Never;
    impl Runner for Never {
        fn run(&self, cmd: &Cmd) -> Result<(), String> {
            panic!("a team instance ran {cmd:?}");
        }
    }
    AgentService::new(Setup {
        os: Os::MacOs,
        paths: Paths {
            ours: root.join("agent.plist"),
            homebrew: Vec::new(),
        },
        program: Program {
            binary: root.join("fluffmind"),
            data_dir: root.join("data"),
            host: "127.0.0.1".into(),
            port: 8788,
            path: None,
            user: String::new(),
        },
        uid: 501,
        itself: false,
        runner: std::sync::Arc::new(Never),
    })
    .0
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

/// Writes say JSON; an attachment upload sends a PNG's raw bytes.
fn request(method: &Method, uri: &str, body: Option<Value>, cookie: Option<&str>) -> Request<Body> {
    let mut builder = Request::builder().method(method.clone()).uri(uri);
    let upload = method == Method::POST && uri.starts_with("/api/attachments?");
    let import = method == Method::POST && uri.ends_with("/import");
    if upload || import {
        builder = builder.header(header::CONTENT_TYPE, "application/octet-stream");
    } else if method != Method::GET && method != Method::HEAD {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    if let Some(cookie) = cookie {
        builder = builder.header(header::COOKIE, cookie);
    }
    let body = match (upload, body) {
        (true, _) => Body::from(&b"\x89PNG\r\n\x1a\nuploaded"[..]),
        (false, _) if import => Body::from(&EMPTY_ZIP[..]),
        (false, body) => body.map_or_else(Body::empty, |b| Body::from(b.to_string())),
    };
    builder.body(body).unwrap()
}

/// A zip with no entry: its end of central directory record alone.
const EMPTY_ZIP: [u8; 22] = *b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0";

async fn login_from(app: &Router, email: &str, password: &str, peer: [u8; 4]) -> Answer {
    let mut request = request(
        &Method::POST,
        "/login",
        Some(json!({ "email": email, "password": password })),
        None,
    );
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from((peer, 50000))));
    call(app, request).await
}

fn cookie_of(answer: &Answer) -> String {
    let set = answer.headers[header::SET_COOKIE].to_str().unwrap();
    set.split(';').next().unwrap().to_string()
}

/// `fm_session=…` of `who`.
async fn sign_in(app: &Router, who: &str) -> String {
    let answer = login_from(app, &email(who), PASSWORD, [127, 0, 0, 1]).await;
    assert_eq!(answer.status, StatusCode::OK, "{who}: {}", answer.text);
    cookie_of(&answer)
}

#[derive(Clone, Copy, Debug)]
enum Class {
    VaultRead,
    VaultWrite,
    VaultOwner,
    Admin,
    UiRead,
    UiWrite,
    Signed,
}

/// Representative routes of each class, on the vault `handbook`. `who` keeps created names
/// apart.
fn routes(class: Class, who: &str) -> Vec<(Method, String, Option<Value>)> {
    let core = "/core/v1/vaults/handbook";
    match class {
        Class::VaultRead => vec![
            (Method::GET, format!("{core}/notes"), None),
            (Method::GET, format!("{core}/notes/welcome"), None),
            (Method::GET, format!("{core}/graph"), None),
            (Method::GET, format!("{core}/search?q=wel"), None),
            (Method::GET, format!("{core}/snapshot"), None),
            // R5c: reading a vault is enough to pin its notes.
            (Method::GET, "/api/vaults/handbook/prefs/pins".into(), None),
            (
                Method::PUT,
                "/api/vaults/handbook/prefs/pins".into(),
                Some(json!({ "pins": ["welcome"] })),
            ),
            // PRD-049 § 9 D12: reading a vault reads its templates.
            (
                Method::GET,
                "/api/vaults/handbook/templates/files".into(),
                None,
            ),
            (
                Method::GET,
                "/api/vaults/handbook/templates/files/templates/a.md".into(),
                None,
            ),
            // ADR-036 § 9: the retention of a vault.
            (
                Method::GET,
                "/api/vaults/handbook/history/settings".into(),
                None,
            ),
            // Card android-3: a reader takes a copy out.
            (Method::GET, "/api/vaults/handbook/export".into(), None),
        ],
        Class::VaultWrite => vec![
            (
                Method::PUT,
                format!("{core}/notes/by-{who}"),
                Some(json!({ "content": "# hi" })),
            ),
            (
                Method::POST,
                format!("{core}/folders"),
                Some(json!({ "path": format!("dir-{who}") })),
            ),
            (Method::POST, format!("{core}/snapshot"), None),
            // Card android-3: only a writer brings one in (`request` sends an empty zip).
            (Method::POST, "/api/vaults/handbook/import".into(), None),
        ],
        Class::VaultOwner => vec![
            (Method::GET, "/api/vaults/handbook/grants".into(), None),
            (
                Method::POST,
                "/api/vaults/handbook/invitations".into(),
                Some(json!({ "role": "read" })),
            ),
            // R6: the vault's agent access and tokens.
            (Method::GET, "/api/vaults/handbook/agent".into(), None),
            (
                Method::PATCH,
                "/api/vaults/handbook/agent".into(),
                Some(json!({ "agentEnabled": true })),
            ),
            (
                Method::POST,
                "/api/vaults/handbook/agent/tokens".into(),
                Some(json!({ "name": format!("by-{who}"), "scope": "read" })),
            ),
            // ADR-033: public page links are the owner's.
            (Method::GET, "/api/vaults/handbook/pages/links".into(), None),
            (
                Method::POST,
                "/api/vaults/handbook/pages/links".into(),
                Some(json!({ "path": "page.html" })),
            ),
            // GitHub vaults: the GitHub side of a vault and "Check now".
            (Method::GET, "/api/vaults/handbook/git".into(), None),
            (Method::POST, "/api/vaults/handbook/git/check".into(), None),
            // PRD-049 § 6: the vault's templates folder (kept as is, so the template
            // read row above finds `templates/a.md` for the next caller).
            (
                Method::PUT,
                "/api/vaults/handbook/templates".into(),
                Some(json!({ "templates": "templates" })),
            ),
            // ADR-036 § 9: the version retention (read row: any reader).
            (
                Method::PUT,
                "/api/vaults/handbook/history/settings".into(),
                Some(json!({ "days": 0 })),
            ),
            // ADR-031 § 1: a module's vault switch (the fixture allows the test module).
            (
                Method::PUT,
                "/api/vaults/handbook/modules/test".into(),
                Some(json!({ "enabled": true })),
            ),
        ],
        Class::Admin => vec![
            // GitHub vaults: a deploy key for a vault to clone.
            (
                Method::POST,
                format!("/api/admin/vaults/gh-{who}/key"),
                None,
            ),
            (Method::GET, "/api/admin/users".into(), None),
            (Method::GET, "/api/admin/teams".into(), None),
            (Method::GET, "/api/admin/vaults".into(), None),
            (
                Method::POST,
                "/api/admin/teams".into(),
                Some(json!({ "name": format!("team-{who}") })),
            ),
            // UI-9: pending invitations, a set-password link (the outsider's, id 5).
            (Method::GET, "/api/admin/invitations".into(), None),
            (
                Method::POST,
                "/api/admin/users/5/password-link".into(),
                None,
            ),
            // ADR-031 § 1: the instance switch of a module.
            (
                Method::PUT,
                "/api/admin/modules/test".into(),
                Some(json!({ "enabled": true })),
            ),
        ],
        Class::UiRead => vec![
            // ADR-036 § 9: a note's versions follow the read role.
            (
                Method::GET,
                "/api/history?id=welcome&vault=handbook".into(),
                None,
            ),
            (Method::GET, "/api/notes".into(), None),
            (Method::GET, "/api/notes/welcome".into(), None),
            (Method::GET, "/api/graph".into(), None),
            (Method::GET, "/api/search?q=welcome".into(), None),
            (Method::GET, "/api/daily-template".into(), None),
            (Method::GET, "/api/sync-status".into(), None),
            // ADR-026: attachments follow the vault's read role.
            (Method::GET, "/api/attachments?vault=handbook".into(), None),
            (
                Method::GET,
                "/api/attachments/pic.png?vault=handbook".into(),
                None,
            ),
            // ADR-033: vault HTML pages follow it too.
            (Method::GET, "/api/pages?vault=handbook".into(), None),
            (
                Method::GET,
                "/api/pages/page.html?vault=handbook".into(),
                None,
            ),
        ],
        Class::UiWrite => vec![
            (
                Method::POST,
                "/api/notes".into(),
                Some(json!({ "id": format!("ui-{who}"), "content": "x" })),
            ),
            (
                Method::POST,
                "/api/folders".into(),
                Some(json!({ "path": format!("ui-dir-{who}") })),
            ),
            // ADR-026 / PRD-046 Q5: uploads and deletes follow the vault's write role.
            (
                Method::POST,
                format!("/api/attachments?vault=handbook&name=up-{who}.png"),
                None,
            ),
            // PRD-051 edit: so does a page save (the text it already holds, so it repeats).
            (
                Method::PUT,
                "/api/pages/page.html?vault=handbook".into(),
                Some(page_save()),
            ),
            // ADR-029 § 3: a move follows it too.
            (
                Method::PATCH,
                format!("/api/attachments/attachments/up-{who}.png?vault=handbook"),
                Some(json!({ "newPath": format!("moved-{who}/up-{who}.png") })),
            ),
            (
                Method::DELETE,
                format!("/api/attachments/moved-{who}/up-{who}.png?vault=handbook"),
                Some(json!({})),
            ),
        ],
        Class::Signed => vec![
            (Method::GET, "/api/session".into(), None),
            (Method::GET, "/api/vaults".into(), None),
            (Method::GET, "/".into(), None),
            // UI-9: one's own sessions.
            (Method::GET, "/api/sessions".into(), None),
            // ADR-031 § 1: the modules (of the vaults one reads).
            (Method::GET, "/api/modules".into(), None),
            // Card A4: Settings → Agents' list (the vaults one owns).
            (Method::GET, "/api/agent/vaults".into(), None),
            // PRD-053 Q1: one's own commit identity.
            (Method::GET, "/api/account/git-identity".into(), None),
            (
                Method::PUT,
                "/api/account/git-identity".into(),
                Some(json!({ "name": who, "email": format!("{who}@git.example") })),
            ),
        ],
    }
}

/// PRD-053 Q1: each member reads and sets their own commit identity, never another's; bad
/// input is a 400 that stores nothing.
#[tokio::test]
async fn members_set_their_own_commit_identity_only() {
    let fixture = team();
    let app = &fixture.app;
    let reader = sign_in(app, "reader").await;
    let writer = sign_in(app, "writer").await;
    let uri = "/api/account/git-identity";
    let get = |cookie: String| async move {
        let answer = call(app, request(&Method::GET, uri, None, Some(&cookie))).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
        answer.json()
    };
    let put = |body: Value, cookie: String| async move {
        call(app, request(&Method::PUT, uri, Some(body), Some(&cookie))).await
    };

    let first = get(reader.clone()).await;
    assert_eq!(first["name"], "");
    assert_eq!(first["repositories"], json!([]));
    let pseudonym = first["pseudonym"].clone();

    let set = json!({ "name": "Reader R", "email": "r@users.noreply.github.com" });
    // A `user` in the body names nobody else.
    let mut body = set.clone();
    body["user"] = json!(fixture.ids["writer"]);
    assert_eq!(put(body, reader.clone()).await.status, StatusCode::OK);
    assert_eq!(get(reader.clone()).await["name"], set["name"]);
    let other = get(writer).await;
    assert_eq!(other["name"], "");
    assert_ne!(other["pseudonym"], pseudonym);

    for bad in [
        json!({ "name": "A", "email": "nope" }),
        json!({ "name": "A <x>", "email": "a@b" }),
        json!({ "name": "A\n", "email": "a@b" }),
        json!({ "name": "A" }),
    ] {
        let answer = put(bad.clone(), reader.clone()).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{bad}");
    }
    assert_eq!(get(reader.clone()).await["email"], set["email"]);

    let cleared = put(json!({ "name": "", "email": "" }), reader).await;
    assert_eq!(cleared.json()["name"], "");
    assert_eq!(cleared.json()["pseudonym"], pseudonym);
}

/// A save of the fixture's `page.html` with what it holds.
fn page_save() -> Value {
    let page = "<p>page</p>";
    let hash = format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(page));
    json!({ "text": page, "expectedContentHash": hash })
}

#[tokio::test]
async fn each_role_gets_its_route_classes_and_no_more() {
    let fixture = team();
    let app = &fixture.app;
    use Class::*;
    // Columns: no grant, read, write (team), owner, admin.
    let who = ["outsider", "reader", "writer", "owner", "admin"];
    let matrix = [
        (VaultRead, [false, true, true, true, true]),
        (VaultWrite, [false, false, true, true, true]),
        (VaultOwner, [false, false, false, true, true]),
        (Admin, [false, false, false, false, true]),
        (UiRead, [false, true, true, true, true]),
        (UiWrite, [false, false, true, true, true]),
        (Signed, [true, true, true, true, true]),
    ];
    for (column, who) in who.iter().enumerate() {
        let cookie = sign_in(app, who).await;
        for (class, allowed) in matrix {
            for (method, uri, body) in routes(class, who) {
                let answer = call(app, request(&method, &uri, body, Some(&cookie))).await;
                if allowed[column] {
                    assert!(
                        answer.status.is_success(),
                        "{who} {class:?} {method} {uri}: {} {}",
                        answer.status,
                        answer.text
                    );
                } else {
                    assert_eq!(
                        answer.status,
                        StatusCode::FORBIDDEN,
                        "{who} {class:?} {method} {uri}: {}",
                        answer.text
                    );
                }
            }
        }
        // No grant on archive: only the admin reaches it.
        let archive = call(
            app,
            request(
                &Method::GET,
                "/core/v1/vaults/archive/notes",
                None,
                Some(&cookie),
            ),
        )
        .await;
        let expected = if *who == "admin" {
            StatusCode::OK
        } else {
            StatusCode::FORBIDDEN
        };
        assert_eq!(archive.status, expected, "{who} archive");
    }
    // No write got through for the roles without one.
    let handbook = fixture.root.path().join("vaults/handbook");
    for who in ["outsider", "reader"] {
        assert!(!handbook.join(format!("by-{who}.md")).exists(), "{who}");
        assert!(!handbook.join(format!("ui-{who}.md")).exists(), "{who}");
        let upload = handbook.join(format!("attachments/up-{who}.png"));
        assert!(!upload.exists(), "{who}");
        assert!(!handbook.join(format!("moved-{who}")).exists(), "{who}");
    }
    assert!(handbook.join("by-writer.md").exists());
}

/// GitHub vaults: keys, branches, clone and update settings are an admin's, even for the
/// vault's owner; its GitHub status and updates are the owner's, never a writer's.
#[tokio::test]
async fn github_routes_refuse_members() {
    let fixture = team();
    let app = &fixture.app;
    let admin_only = [
        (Method::GET, "/api/admin/vaults/handbook/key", None),
        (Method::POST, "/api/admin/vaults/handbook/key", None),
        (Method::DELETE, "/api/admin/vaults/handbook/key", None),
        (
            Method::POST,
            "/api/admin/vaults/gh/branches",
            Some(json!({ "url": "https://github.com/o/r" })),
        ),
        (
            Method::POST,
            "/api/admin/vaults/gh/clone",
            Some(json!({ "url": "https://github.com/o/r", "branch": "main", "path": "/tmp/gh" })),
        ),
        (
            Method::PATCH,
            "/api/admin/vaults/handbook/git",
            Some(json!({ "update": "notify" })),
        ),
    ];
    let owner_only = [
        (Method::GET, "/api/vaults/handbook/git", None),
        (Method::POST, "/api/vaults/handbook/git/check", None),
        (Method::POST, "/api/vaults/handbook/git/apply", None),
        // ADR-034 § 5: only an owner claims the vault's Git writer.
        (Method::POST, "/api/vaults/handbook/git/claim", None),
    ];
    for who in ["reader", "writer", "owner"] {
        let cookie = sign_in(app, who).await;
        let refused = admin_only.iter().chain(if who == "owner" {
            &[][..]
        } else {
            &owner_only[..]
        });
        for (method, uri, body) in refused {
            let answer = call(app, request(method, uri, body.clone(), Some(&cookie))).await;
            assert_eq!(answer.status, StatusCode::FORBIDDEN, "{who} {method} {uri}");
        }
    }
    // The owner passes the gate; handbook's snapshots do not push, so there is nothing to claim.
    let cookie = sign_in(app, "owner").await;
    let claim = request(
        &Method::POST,
        "/api/vaults/handbook/git/claim",
        None,
        Some(&cookie),
    );
    assert_eq!(call(app, claim).await.status, StatusCode::CONFLICT);
    assert!(!fixture.data.join("keys/handbook/id_ed25519").exists());
}

/// R5c: pins are per account and per vault; a renamed note keeps its pins, a deleted one
/// leaves every list.
#[tokio::test]
async fn each_member_keeps_their_own_pins() {
    let fixture = team();
    let app = &fixture.app;
    let pins = "/api/vaults/handbook/prefs/pins";
    let reader = sign_in(app, "reader").await;
    let writer = sign_in(app, "writer").await;
    let get = |cookie: String| async move {
        let answer = call(app, request(&Method::GET, pins, None, Some(&cookie))).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
        answer.json()["pins"].clone()
    };
    let put = |cookie: String, body: Value| async move {
        call(app, request(&Method::PUT, pins, Some(body), Some(&cookie))).await
    };
    let send = |method: Method, uri: &str, body: Option<Value>, cookie: &str| {
        call(app, request(&method, uri, body, Some(cookie)))
    };
    assert_eq!(get(reader.clone()).await, json!([]));
    let note = Some(json!({ "content": "# plan" }));
    let created = send(
        Method::PUT,
        "/core/v1/vaults/handbook/notes/plan",
        note,
        &writer,
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED);

    let set = put(reader.clone(), json!({ "pins": ["welcome"] })).await;
    assert_eq!(set.json(), json!({ "pins": ["welcome"] }));
    // Unknown ids are dropped, duplicates kept once, the order kept.
    let set = put(
        writer.clone(),
        json!({ "pins": ["plan", " welcome ", "missing", "plan"] }),
    )
    .await;
    assert_eq!(set.json(), json!({ "pins": ["plan", "welcome"] }));
    assert_eq!(get(reader.clone()).await, json!(["welcome"]));
    assert_eq!(get(writer.clone()).await, json!(["plan", "welcome"]));
    for bad in [json!({}), json!({ "pins": "plan" }), json!({ "pins": [1] })] {
        let answer = put(writer.clone(), bad.clone()).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{bad}");
    }

    // No grant on the vault: 403, for reads and writes.
    let outsider = sign_in(app, "outsider").await;
    let answer = send(Method::GET, pins, None, &outsider).await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);
    let answer = put(outsider, json!({ "pins": ["welcome"] })).await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);
    let archive = "/api/vaults/archive/prefs/pins";
    let answer = send(Method::GET, archive, None, &reader).await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);

    // Renames (a note, then its folder) carry the pins; a delete drops them for everyone.
    let moved = Some(json!({ "newId": "plans/plan" }));
    let answer = send(
        Method::PATCH,
        "/core/v1/vaults/handbook/notes/plan",
        moved,
        &writer,
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    assert_eq!(get(writer.clone()).await, json!(["plans/plan", "welcome"]));
    let moved = Some(json!({ "newPath": "done" }));
    let answer = send(Method::PATCH, "/api/folders/plans", moved, &writer).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    assert_eq!(get(writer.clone()).await, json!(["done/plan", "welcome"]));
    let answer = send(Method::DELETE, "/api/notes/welcome", None, &writer).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    assert_eq!(get(writer.clone()).await, json!(["done/plan"]));
    assert_eq!(get(reader.clone()).await, json!([]));
    let answer = send(
        Method::DELETE,
        "/api/folders/done?recursive=1",
        None,
        &writer,
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    assert_eq!(get(writer.clone()).await, json!([]));
    // A stored id whose note went away outside the API is never returned.
    Store::open(&fixture.data)
        .unwrap()
        .set_pins(
            Some(fixture.ids["writer"]),
            "handbook",
            &["gone".to_string(), "by-nobody".to_string()],
        )
        .unwrap();
    assert_eq!(get(writer).await, json!([]));
}

/// The core's bearer token is nobody's account: it has no pins to read or write.
#[tokio::test]
async fn the_bearer_token_has_no_pins_in_team_mode() {
    let fixture = team_with(Some("core-token"));
    let answer = call(
        &fixture.app,
        Request::builder()
            .uri("/api/vaults/handbook/prefs/pins")
            .header(header::AUTHORIZATION, "Bearer core-token")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN, "{}", answer.text);
}

#[tokio::test]
async fn the_vault_list_and_the_session_follow_the_grants() {
    let fixture = team();
    let app = &fixture.app;
    let vaults = |cookie: String| async move {
        call(
            app,
            request(&Method::GET, "/api/vaults", None, Some(&cookie)),
        )
        .await
        .json()
    };
    let reader = sign_in(app, "reader").await;
    // No `name` in fluffmind.toml: the id stands for it.
    assert_eq!(
        vaults(reader.clone()).await,
        json!([{ "id": "handbook", "name": "handbook", "role": "read", "templates": "templates" }])
    );
    assert_eq!(
        vaults(sign_in(app, "writer").await).await,
        json!([{ "id": "handbook", "name": "handbook", "role": "write", "templates": "templates" }])
    );
    assert_eq!(vaults(sign_in(app, "outsider").await).await, json!([]));
    assert_eq!(
        vaults(sign_in(app, "admin").await).await,
        json!([
            { "id": "handbook", "name": "handbook", "role": "owner", "templates": "templates" },
            { "id": "archive", "name": "archive", "role": "owner", "templates": "templates" }
        ])
    );
    let session = call(
        app,
        request(&Method::GET, "/api/session", None, Some(&reader)),
    )
    .await;
    assert_eq!(
        session.json(),
        json!({ "mode": "users", "git": false, "user": {
            "id": fixture.ids["reader"], "email": "reader@example.org", "name": "reader", "admin": false
        } })
    );
}

/// PRD-044 UI-3: a UI call names its vault (`?vault=`); the member's role on that vault
/// decides, never their role on another one. An encoded id names no vault (403).
#[tokio::test]
async fn the_ui_api_checks_the_role_on_the_vault_the_call_names() {
    let fixture = team();
    let app = &fixture.app;
    let vaults = fixture.root.path().join("vaults");
    let reader = sign_in(app, "reader").await;
    let writer = sign_in(app, "writer").await;
    let admin = sign_in(app, "admin").await;
    let status = |method: Method, uri: &str, body: Option<Value>, cookie: &str| {
        let request = request(&method, uri, body, Some(cookie));
        async move { call(app, request).await.status }
    };
    let note = |id: &str| Some(json!({ "id": id, "content": "x" }));

    assert_eq!(
        status(Method::GET, "/api/notes?vault=handbook", None, &reader).await,
        StatusCode::OK
    );
    for uri in [
        "/api/notes?vault=archive",
        "/api/notes/old?vault=archive",
        "/api/events?vault=archive",
    ] {
        assert_eq!(
            status(Method::GET, uri, None, &reader).await,
            StatusCode::FORBIDDEN,
            "{uri}"
        );
    }
    assert_eq!(
        status(Method::GET, "/api/notes?vault=%68andbook", None, &reader).await,
        StatusCode::FORBIDDEN
    );
    // Read on handbook: no write there, whatever the vault named.
    assert_eq!(
        status(
            Method::POST,
            "/api/notes?vault=handbook",
            note("by-reader"),
            &reader
        )
        .await,
        StatusCode::FORBIDDEN
    );
    // Write on handbook only.
    assert_eq!(
        status(
            Method::POST,
            "/api/notes?vault=handbook",
            note("by-writer"),
            &writer
        )
        .await,
        StatusCode::OK
    );
    assert_eq!(
        status(
            Method::POST,
            "/api/notes?vault=archive",
            note("by-writer"),
            &writer
        )
        .await,
        StatusCode::FORBIDDEN
    );
    // The admin owns every vault: the write lands in the vault named, not the first one.
    assert_eq!(
        status(
            Method::POST,
            "/api/notes?vault=archive",
            note("by-admin"),
            &admin
        )
        .await,
        StatusCode::OK
    );
    assert!(vaults.join("handbook/by-writer.md").exists());
    assert!(vaults.join("archive/by-admin.md").exists());
    assert!(!vaults.join("handbook/by-admin.md").exists());
    assert!(!vaults.join("handbook/by-reader.md").exists());
    assert!(!vaults.join("archive/by-writer.md").exists());
    assert_eq!(
        status(Method::GET, "/api/notes?vault=nope", None, &admin).await,
        StatusCode::NOT_FOUND
    );
}

/// Every route answers 401 without an account, except `/health`, the sign-in page and the
/// invitation pages; pages get the sign-in page, never the app.
#[tokio::test]
async fn every_route_but_health_login_and_invitations_needs_an_account() {
    let fixture = team();
    let app = &fixture.app;
    let mut every: Vec<(Method, String, Option<Value>)> = Vec::new();
    for class in [
        Class::VaultRead,
        Class::VaultWrite,
        Class::VaultOwner,
        Class::Admin,
        Class::UiRead,
        Class::UiWrite,
        Class::Signed,
    ] {
        every.extend(routes(class, "anon"));
    }
    let more = [
        (
            Method::PUT,
            "/api/vaults/handbook/grants/users/2",
            Some(json!({ "role": "owner" })),
        ),
        (Method::DELETE, "/api/vaults/handbook/grants/teams/1", None),
        (
            Method::PATCH,
            "/api/admin/users/2",
            Some(json!({ "admin": true })),
        ),
        (Method::DELETE, "/api/admin/teams/1", None),
        (Method::PUT, "/api/admin/teams/1/members/5", None),
        (Method::DELETE, "/api/admin/teams/1/members/5", None),
        (
            Method::POST,
            "/api/admin/invitations",
            Some(json!({ "team": 1 })),
        ),
        (
            Method::PUT,
            "/api/admin/vaults/x",
            Some(json!({ "path": "/" })),
        ),
        (Method::DELETE, "/api/admin/vaults/handbook", None),
        (Method::DELETE, "/api/vaults/handbook/agent/tokens/x", None),
        // GitHub vaults.
        (Method::GET, "/api/admin/vaults/x/key", None),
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
            "/api/admin/vaults/handbook/git",
            Some(json!({ "update": "notify" })),
        ),
        (Method::POST, "/api/vaults/handbook/git/apply", None),
        (Method::POST, "/api/vaults/handbook/git/claim", None),
        // UI-9.
        (Method::DELETE, "/api/sessions/x", None),
        (Method::POST, "/api/sessions/revoke-all", None),
        (
            Method::POST,
            "/api/account/password",
            Some(json!({ "current": PASSWORD, "password": "a new password" })),
        ),
        (Method::DELETE, "/api/admin/invitations/1", None),
        (Method::POST, "/api/admin/users/2/sign-out", None),
        // RS1: the solo device list (none in team mode).
        (Method::GET, "/api/devices", None),
        (Method::DELETE, "/api/devices/x", None),
        // RS2: remote servers (none in team mode).
        (Method::GET, "/api/remotes", None),
        (
            Method::POST,
            "/api/remotes",
            Some(json!({ "url": "http://127.0.0.1:1", "secret": "x" })),
        ),
        (Method::DELETE, "/api/remotes/x", None),
        // Card A5: the agent service switch (none in team mode).
        (Method::GET, "/api/system/agent-service", None),
        (
            Method::PUT,
            "/api/system/agent-service",
            Some(json!({ "on": true })),
        ),
        // Card A8: the command on PATH (none in team mode).
        (Method::GET, "/api/system/cli-path", None),
        (Method::POST, "/api/system/cli-path", Some(json!({}))),
        (Method::DELETE, "/api/system/cli-path", Some(json!({}))),
        (Method::GET, "/api/system/menu-entry", None),
        (Method::POST, "/api/system/menu-entry", Some(json!({}))),
        (Method::DELETE, "/api/system/menu-entry", Some(json!({}))),
        (
            Method::PUT,
            "/api/lock",
            Some(json!({ "mode": "password", "secret": "a new password" })),
        ),
        // R6: agent routes take an agent token, never a session.
        (Method::GET, "/api/agent/workspace", None),
        (Method::GET, "/api/agent/notes/search?q=w", None),
        (Method::GET, "/api/agent/notes/welcome", None),
        (Method::GET, "/api/agent/notes/welcome/backlinks", None),
        (
            Method::PUT,
            "/api/agent/notes/welcome",
            Some(json!({ "content": "x" })),
        ),
        // Agent API 2 (card agents-2-api-gaps).
        (Method::GET, "/api/agent/notes?where=status%3Dready", None),
        (
            Method::POST,
            "/api/agent/notes",
            Some(json!({ "id": "x", "content": "x" })),
        ),
        (
            Method::PATCH,
            "/api/agent/notes/welcome/frontmatter",
            Some(json!({ "set": { "a": 1 }, "expectedContentHash": "0".repeat(64) })),
        ),
        (
            Method::POST,
            "/api/agent/notes/welcome/move",
            Some(json!({ "to": "x" })),
        ),
        (Method::GET, "/api/agent/graph", None),
        // Agent API 3 (card history-6).
        (Method::GET, "/api/agent/versions?id=welcome", None),
        (
            Method::POST,
            "/api/agent/versions/1/restore",
            Some(json!({ "id": "welcome", "expectedContentHash": "0".repeat(64) })),
        ),
        (
            Method::POST,
            "/api/agent/tasks",
            Some(json!({ "content": "x" })),
        ),
        (
            Method::POST,
            "/api/mcp",
            Some(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })),
        ),
        (Method::GET, "/core/v1/events", None),
        (Method::GET, "/api/events", None),
        (Method::POST, "/logout", None),
        (Method::GET, "/notes/welcome", None),
        (Method::GET, "/api/deployment-info", None),
        // Only `/invite/{token}` is public, not a deeper path into the SPA fallback.
        (Method::GET, "/invite/x/y", None),
        (Method::GET, "/invite/x/_nuxt/app.js", None),
        (Method::GET, "/password/x/y", None),
    ];
    every.extend(more.into_iter().map(|(m, u, b)| (m, u.to_string(), b)));
    for (method, uri, body) in every {
        for cookie in [None, Some("fm_session=forged")] {
            let answer = call(app, request(&method, &uri, body.clone(), cookie)).await;
            assert_eq!(
                answer.status,
                StatusCode::UNAUTHORIZED,
                "{method} {uri} {cookie:?}"
            );
            assert!(!answer.text.contains("the app"), "{method} {uri}");
            assert!(!answer.text.contains("# welcome"), "{method} {uri}");
        }
    }
    let page = call(app, request(&Method::GET, "/notes/welcome", None, None)).await;
    assert!(page.text.contains("name=\"email\""), "{}", page.text);
    let login = call(app, request(&Method::GET, "/login", None, None)).await;
    assert_eq!(login.status, StatusCode::OK);
    let health = call(app, request(&Method::GET, "/health", None, None)).await;
    assert_eq!(health.status, StatusCode::OK);
    // The installable app's icon (static, no data).
    let icon = call(app, request(&Method::GET, "/icon-192.png", None, None)).await;
    assert_eq!((icon.status, icon.text.as_str()), (StatusCode::OK, "png"));
    // An unknown invitation is public but gone.
    let invite = call(
        app,
        request(
            &Method::GET,
            &format!("/invite/{}", "a".repeat(64)),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(invite.status, StatusCode::GONE);
    let password = call(
        app,
        request(
            &Method::GET,
            &format!("/password/{}", "a".repeat(64)),
            None,
            None,
        ),
    )
    .await;
    assert_eq!(password.status, StatusCode::GONE);
    // The vault entries are untouched.
    let text = std::fs::read_to_string(fixture.data.join("fluffmind.toml")).unwrap();
    assert_eq!(text, TOML);
}

/// RS2 (ADR-025 § 5): a team server never relays to other servers. `/api/remotes*` is an
/// unknown route: 404 to an admin, 403 to anyone else (as every unknown `/api/*`). So is the
/// agent service switch (card A5) and the command on PATH (card A8): a desktop's.
#[tokio::test]
async fn a_team_instance_has_no_remote_servers() {
    let fixture = team();
    let app = &fixture.app;
    let routes = [
        (Method::GET, "/api/system/cli-path", None),
        (Method::POST, "/api/system/cli-path", Some(json!({}))),
        (Method::DELETE, "/api/system/cli-path", Some(json!({}))),
        (Method::GET, "/api/system/agent-service", None),
        (
            Method::PUT,
            "/api/system/agent-service",
            Some(json!({ "on": true })),
        ),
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
    ];
    for (who, expected) in [
        ("admin", StatusCode::NOT_FOUND),
        ("owner", StatusCode::FORBIDDEN),
    ] {
        let cookie = sign_in(app, who).await;
        for (method, uri, body) in routes.clone() {
            let answer = call(app, request(&method, uri, body, Some(&cookie))).await;
            assert_eq!(answer.status, expected, "{who} {method} {uri}");
        }
    }
    assert!(!fixture.root.path().join("agent.plist").exists());
    assert!(!fixture.root.path().join("bin").exists());
}

/// Reads SSE `data:` lines from an open event stream until `count` arrived or `wait` ran
/// out; `None` once the stream ended.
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

#[tokio::test]
async fn events_reach_only_the_vaults_a_member_can_read() {
    let fixture = team();
    let app = &fixture.app;
    let admin = sign_in(app, "admin").await;
    let reader = sign_in(app, "reader").await;
    let open = |cookie: &str| request(&Method::GET, "/core/v1/events", None, Some(cookie));
    let mut reader_stream = app
        .clone()
        .oneshot(open(&reader))
        .await
        .unwrap()
        .into_body();
    let mut admin_stream = app.clone().oneshot(open(&admin)).await.unwrap().into_body();
    let quiet = std::time::Duration::from_millis(200);

    let write = |vault: &str, note: &str| {
        request(
            &Method::PUT,
            &format!("/core/v1/vaults/{vault}/notes/{note}"),
            Some(json!({ "content": "# x" })),
            Some(&admin),
        )
    };
    assert_eq!(
        call(app, write("archive", "secret")).await.status,
        StatusCode::CREATED
    );
    assert_eq!(
        call(app, write("handbook", "shared")).await.status,
        StatusCode::CREATED
    );
    assert_eq!(
        next_events(&mut reader_stream, 2, quiet).await.unwrap(),
        [json!({ "vault": "handbook", "change": "created", "id": "shared" })],
        "the archive event is filtered out"
    );
    assert_eq!(
        next_events(&mut admin_stream, 2, quiet)
            .await
            .unwrap()
            .len(),
        2,
        "an admin sees both vaults"
    );

    // A grant given while connected applies to the next event.
    let grant = request(
        &Method::PUT,
        &format!("/api/vaults/archive/grants/users/{}", fixture.ids["reader"]),
        Some(json!({ "role": "read" })),
        Some(&admin),
    );
    assert_eq!(call(app, grant).await.status, StatusCode::OK);
    call(app, write("archive", "now-shared")).await;
    assert_eq!(
        next_events(&mut reader_stream, 1, quiet).await.unwrap(),
        [json!({ "vault": "archive", "change": "created", "id": "now-shared" })]
    );

    // A disabled account's stream ends at once, with no change to wait for.
    let disable = request(
        &Method::PATCH,
        &format!("/api/admin/users/{}", fixture.ids["reader"]),
        Some(json!({ "disabled": true })),
        Some(&admin),
    );
    assert_eq!(call(app, disable).await.status, StatusCode::OK);
    assert_eq!(next_events(&mut reader_stream, 1, quiet).await, None);
    // Another member's stream lives on.
    call(app, write("handbook", "after")).await;
    assert_eq!(
        next_events(&mut admin_stream, 1, quiet)
            .await
            .unwrap()
            .len(),
        1
    );

    // A logout ends that session's idle stream too.
    let owner = sign_in(app, "owner").await;
    let mut owner_stream = app.clone().oneshot(open(&owner)).await.unwrap().into_body();
    let logout = request(&Method::POST, "/logout", None, Some(&owner));
    assert_eq!(call(app, logout).await.status, StatusCode::OK);
    assert_eq!(next_events(&mut owner_stream, 1, quiet).await, None);

    // The UI stream (`/api/events`) follows the same rule.
    let writer = sign_in(app, "writer").await;
    let ui = request(&Method::GET, "/api/events", None, Some(&writer));
    let mut ui_stream = app.clone().oneshot(ui).await.unwrap().into_body();
    call(app, write("archive", "hidden")).await;
    call(app, write("handbook", "seen")).await;
    let events = next_events(&mut ui_stream, 2, quiet).await.unwrap();
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(events[0]["workspaceId"], "handbook");
    assert_eq!(events[0]["noteId"], "seen");
}

async fn accept(app: &Router, path: &str, who: &str) -> Answer {
    call(
        app,
        request(
            &Method::POST,
            path,
            Some(json!({ "name": who, "email": email(who), "password": PASSWORD })),
            None,
        ),
    )
    .await
}

#[tokio::test]
async fn an_invitation_link_is_single_use_expires_and_grants_what_it_names() {
    let fixture = team();
    let app = &fixture.app;
    let admin = sign_in(app, "admin").await;
    let invite = call(
        app,
        request(
            &Method::POST,
            "/api/admin/invitations",
            Some(json!({ "team": fixture.writers, "vault": "archive", "role": "read", "expiresInHours": 2 })),
            Some(&admin),
        ),
    )
    .await;
    assert_eq!(invite.status, StatusCode::OK, "{}", invite.text);
    let path = invite.json()["path"].as_str().unwrap().to_string();
    assert!(path.starts_with("/invite/") && path.len() == "/invite/".len() + 64);

    let page = call(app, request(&Method::GET, &path, None, None)).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.text.contains("name=\"name\"") && page.text.contains("new-password"));
    assert!(!page.text.contains(&path[8..]), "the token is not echoed");

    // Bad input keeps the link usable.
    let short = call(
        app,
        request(
            &Method::POST,
            &path,
            Some(json!({ "name": "N", "email": "n@x.org", "password": "short" })),
            None,
        ),
    )
    .await;
    assert_eq!(short.status, StatusCode::BAD_REQUEST);
    // A taken email gets the same answer as bad input: the link tells nobody who has an
    // account.
    let taken = accept(app, &path, "reader").await;
    assert_eq!(taken.status, StatusCode::BAD_REQUEST);
    assert_eq!(taken.text, short.text);

    let joined = accept(app, &path, "newcomer").await;
    assert_eq!(joined.status, StatusCode::OK, "{}", joined.text);
    let newcomer = cookie_of(&joined);
    // The team (write on handbook) and the vault grant (read on archive).
    let put = |vault: &str| {
        request(
            &Method::PUT,
            &format!("/core/v1/vaults/{vault}/notes/from-newcomer"),
            Some(json!({ "content": "hi" })),
            Some(&newcomer),
        )
    };
    assert_eq!(call(app, put("handbook")).await.status, StatusCode::CREATED);
    assert_eq!(
        call(app, put("archive")).await.status,
        StatusCode::FORBIDDEN
    );
    let read = request(
        &Method::GET,
        "/core/v1/vaults/archive/notes",
        None,
        Some(&newcomer),
    );
    assert_eq!(call(app, read).await.status, StatusCode::OK);

    // Single use.
    assert_eq!(accept(app, &path, "second").await.status, StatusCode::GONE);
    assert_eq!(
        call(app, request(&Method::GET, &path, None, None))
            .await
            .status,
        StatusCode::GONE
    );

    // Expired.
    let store = Store::open(&fixture.data).unwrap();
    let expired = store
        .create_invitation(Some(fixture.writers), None, None, 1)
        .unwrap();
    let path = format!("/invite/{expired}");
    assert_eq!(
        call(app, request(&Method::GET, &path, None, None))
            .await
            .status,
        StatusCode::GONE
    );
    assert_eq!(accept(app, &path, "late").await.status, StatusCode::GONE);

    // A vault owner invites onto their vault; a reader cannot.
    let owner = sign_in(app, "owner").await;
    let by_owner = request(
        &Method::POST,
        "/api/vaults/handbook/invitations",
        Some(json!({ "role": "write" })),
        Some(&owner),
    );
    let answer = call(app, by_owner).await;
    assert_eq!(answer.status, StatusCode::OK);
    let joined = accept(app, answer.json()["path"].as_str().unwrap(), "Émile").await;
    assert_eq!(joined.status, StatusCode::OK, "{}", joined.text);
    // A non-ASCII address signs in again, ASCII case aside.
    let again = login_from(app, "ÉMILE@EXAMPLE.ORG", PASSWORD, [127, 0, 0, 1]).await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.text);
    let guest = cookie_of(&joined);
    let vaults = call(
        app,
        request(&Method::GET, "/api/vaults", None, Some(&guest)),
    )
    .await;
    assert_eq!(
        vaults.json(),
        json!([{ "id": "handbook", "name": "handbook", "role": "write", "templates": "templates" }])
    );
    let reader = sign_in(app, "reader").await;
    let by_reader = request(
        &Method::POST,
        "/api/vaults/handbook/invitations",
        Some(json!({ "role": "owner" })),
        Some(&reader),
    );
    assert_eq!(call(app, by_reader).await.status, StatusCode::FORBIDDEN);
    // Team invitations are an admin's.
    let team_invite = request(
        &Method::POST,
        "/api/admin/invitations",
        Some(json!({ "team": fixture.writers })),
        Some(&owner),
    );
    assert_eq!(call(app, team_invite).await.status, StatusCode::FORBIDDEN);
}

/// R7: a migrated account (no password) gets one by link; the happy path is in
/// `tests/migrate.rs`.
#[tokio::test]
async fn a_set_password_link_ends_old_sessions_expires_and_dies_with_a_disabled_account() {
    let fixture = team();
    let app = &fixture.app;
    let store = Store::open(&fixture.data).unwrap();
    let set = |path: &str| {
        request(
            &Method::POST,
            path,
            Some(json!({ "password": "a brand new password" })),
            None,
        )
    };

    // The reader's old session ends with the new password.
    let old = sign_in(app, "reader").await;
    let token = store
        .create_password_link(fixture.ids["reader"], i64::MAX)
        .unwrap();
    let path = format!("/password/{token}");
    assert_eq!(call(app, set(&path)).await.status, StatusCode::OK);
    let notes = request(&Method::GET, "/api/notes", None, Some(&old));
    assert_eq!(call(app, notes).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        login_from(app, &email("reader"), PASSWORD, [127, 0, 0, 1])
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );

    let expired = store
        .create_password_link(fixture.ids["writer"], 1)
        .unwrap();
    let path = format!("/password/{expired}");
    let page = call(app, request(&Method::GET, &path, None, None)).await;
    assert_eq!(page.status, StatusCode::GONE);
    assert_eq!(call(app, set(&path)).await.status, StatusCode::GONE);

    let token = store
        .create_password_link(fixture.ids["outsider"], i64::MAX)
        .unwrap();
    store
        .update_user(fixture.ids["outsider"], None, None, Some(true))
        .unwrap();
    let path = format!("/password/{token}");
    assert_eq!(call(app, set(&path)).await.status, StatusCode::GONE);
}

#[tokio::test]
async fn a_disabled_users_sessions_stop_working_at_once() {
    let fixture = team();
    let app = &fixture.app;
    let admin = sign_in(app, "admin").await;
    let writer = sign_in(app, "writer").await;
    let notes = || request(&Method::GET, "/api/notes", None, Some(&writer));
    assert_eq!(call(app, notes()).await.status, StatusCode::OK);

    let disable = request(
        &Method::PATCH,
        &format!("/api/admin/users/{}", fixture.ids["writer"]),
        Some(json!({ "disabled": true })),
        Some(&admin),
    );
    assert_eq!(call(app, disable).await.status, StatusCode::OK);
    assert_eq!(call(app, notes()).await.status, StatusCode::UNAUTHORIZED);
    let again = login_from(app, &email("writer"), PASSWORD, [127, 0, 0, 1]).await;
    assert_eq!(again.status, StatusCode::FORBIDDEN);
    assert!(again.headers.get(header::SET_COOKIE).is_none());

    // The last admin cannot lock themselves out.
    let me = request(
        &Method::PATCH,
        &format!("/api/admin/users/{}", fixture.ids["admin"]),
        Some(json!({ "disabled": true })),
        Some(&admin),
    );
    assert_eq!(call(app, me).await.status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn admins_edit_vault_entries_and_the_file_keeps_its_comments() {
    let fixture = team();
    let app = &fixture.app;
    let admin = sign_in(app, "admin").await;
    let owner = sign_in(app, "owner").await;
    let put = |cookie: &str, id: &str, body: Value| {
        request(
            &Method::PUT,
            &format!("/api/admin/vaults/{id}"),
            Some(body),
            Some(cookie),
        )
    };

    let refused = call(app, put(&owner, "notes", json!({ "path": "/" }))).await;
    assert_eq!(
        refused.status,
        StatusCode::FORBIDDEN,
        "an owner is no admin"
    );
    let added = call(
        app,
        put(
            &admin,
            "notes",
            json!({ "path": "../vaults/notes", "git": "commit" }),
        ),
    )
    .await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);
    assert!(
        fixture.root.path().join("vaults/notes").is_dir(),
        "the folder is created"
    );
    let text = std::fs::read_to_string(fixture.data.join("fluffmind.toml")).unwrap();
    for kept in ["# team instance", "# the team's notes", "mode = \"users\""] {
        assert!(text.contains(kept), "{kept}: {text}");
    }
    assert!(
        text.contains("id = \"notes\"") && text.contains("git = \"commit\""),
        "{text}"
    );
    // Served at once, no restart.
    let note = request(
        &Method::PUT,
        "/core/v1/vaults/notes/notes/hello",
        Some(json!({ "content": "# Hello" })),
        Some(&admin),
    );
    assert_eq!(call(app, note).await.status, StatusCode::CREATED);
    assert!(fixture.root.path().join("vaults/notes/hello.md").exists());
    let listed = call(
        app,
        request(&Method::GET, "/api/admin/vaults", None, Some(&admin)),
    )
    .await;
    assert_eq!(listed.json()["vaults"][2]["path"], "../vaults/notes");

    // A bad entry changes nothing.
    let bad = call(
        app,
        put(
            &admin,
            "bad",
            json!({ "path": "x", "contentRoots": ["../up"] }),
        ),
    )
    .await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
    let missing = call(
        app,
        put(&admin, "archive", json!({ "path": "/does/not/exist" })),
    )
    .await;
    assert_eq!(
        missing.status,
        StatusCode::BAD_REQUEST,
        "an edited entry's folder must exist"
    );
    // Roots that would hand out more than a folder of notes: refused before any folder is
    // created or the file written.
    for (path, why) in [
        ("/", "filesystem root"),
        ("/etc", "system folder"),
        (".", "data dir"),
        ("vaults/inside-data", "data dir"),
        ("..", "data dir"),
        ("../vaults", "vault \"handbook\""),
        ("../vaults/handbook/sub", "vault \"handbook\""),
        ("../vaults/archive", "vault \"archive\""),
    ] {
        let answer = call(app, put(&admin, "evil", json!({ "path": path }))).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{path}");
        let error = answer.json()["error"].as_str().unwrap_or("").to_string();
        assert!(error.contains(why), "{path}: {error}");
    }
    assert!(!fixture.data.join("vaults").exists());
    assert!(!fixture.root.path().join("vaults/handbook/sub").exists());
    let repoint = call(
        app,
        put(&admin, "archive", json!({ "path": "../vaults/handbook" })),
    )
    .await;
    assert_eq!(
        repoint.status,
        StatusCode::BAD_REQUEST,
        "an edit may not overlap either"
    );
    assert_eq!(
        std::fs::read_to_string(fixture.data.join("fluffmind.toml")).unwrap(),
        text
    );

    // Removing an entry keeps its folder and drops its grants.
    let grant = request(
        &Method::PUT,
        &format!("/api/vaults/notes/grants/users/{}", fixture.ids["reader"]),
        Some(json!({ "role": "write" })),
        Some(&admin),
    );
    assert_eq!(call(app, grant).await.status, StatusCode::OK);
    let pin = request(
        &Method::PUT,
        "/api/vaults/notes/prefs/pins",
        Some(json!({ "pins": ["hello"] })),
        Some(&admin),
    );
    assert_eq!(call(app, pin).await.json(), json!({ "pins": ["hello"] }));
    let delete = request(
        &Method::DELETE,
        "/api/admin/vaults/notes",
        None,
        Some(&admin),
    );
    assert_eq!(call(app, delete).await.status, StatusCode::OK);
    assert!(fixture.root.path().join("vaults/notes/hello.md").exists());
    let gone = request(
        &Method::GET,
        "/core/v1/vaults/notes/notes",
        None,
        Some(&admin),
    );
    assert_eq!(call(app, gone).await.status, StatusCode::NOT_FOUND);
    // Re-created with the same id, it starts with no grant and no pins.
    call(
        app,
        put(&admin, "notes", json!({ "path": "../vaults/notes" })),
    )
    .await;
    let pins = request(
        &Method::GET,
        "/api/vaults/notes/prefs/pins",
        None,
        Some(&admin),
    );
    assert_eq!(call(app, pins).await.json(), json!({ "pins": [] }));
    let reader = sign_in(app, "reader").await;
    let read = request(
        &Method::GET,
        "/core/v1/vaults/notes/notes",
        None,
        Some(&reader),
    );
    assert_eq!(call(app, read).await.status, StatusCode::FORBIDDEN);
}

/// PRD-049 § 6: a vault's owners set its templates folder (`templates` by default, inside the
/// content roots); the rest of its entry stays an admin's.
#[tokio::test]
async fn vault_owners_set_the_templates_folder_and_nothing_else() {
    let fixture = team();
    let app = &fixture.app;
    let admin = sign_in(app, "admin").await;
    let owner = sign_in(app, "owner").await;
    let set = |cookie: &str, folder: &str| {
        request(
            &Method::PUT,
            "/api/vaults/handbook/templates",
            Some(json!({ "templates": folder })),
            Some(cookie),
        )
    };
    let listed = |cookie: String| async move {
        call(
            app,
            request(&Method::GET, "/api/vaults", None, Some(&cookie)),
        )
        .await
        .json()[0]["templates"]
            .clone()
    };
    let toml = || std::fs::read_to_string(fixture.data.join("fluffmind.toml")).unwrap();

    let answer = call(app, set(&owner, "meta/templates/")).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    assert_eq!(
        answer.json(),
        json!({ "id": "handbook", "templates": "meta/templates" })
    );
    let text = toml();
    assert!(text.contains("templates = \"meta/templates\""), "{text}");
    for kept in ["# team instance", "# the team's notes"] {
        assert!(text.contains(kept), "{kept}: {text}");
    }
    assert_eq!(listed(owner.clone()).await, "meta/templates");
    assert_eq!(listed(sign_in(app, "reader").await).await, "meta/templates");

    // Refused with a message, nothing written.
    for (folder, why) in [
        ("/meta/templates", "absolute"),
        ("../x", "\"..\""),
        (".obsidian/t", "hidden"),
    ] {
        let answer = call(app, set(&owner, folder)).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{folder}");
        let error = answer.json()["error"].as_str().unwrap_or("").to_string();
        assert!(error.contains(why), "{folder}: {error}");
    }
    let bad_body = request(
        &Method::PUT,
        "/api/vaults/handbook/templates",
        Some(json!({ "templates": 3 })),
        Some(&owner),
    );
    assert_eq!(call(app, bad_body).await.status, StatusCode::BAD_REQUEST);
    assert_eq!(toml(), text);

    // Writers, readers and the vault's owner on the admin route: 403.
    for who in ["writer", "reader"] {
        let cookie = sign_in(app, who).await;
        let answer = call(app, set(&cookie, "x")).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{who}");
    }
    let entry = request(
        &Method::PUT,
        "/api/admin/vaults/handbook",
        Some(json!({ "path": "../vaults/handbook", "templates": "x" })),
        Some(&owner),
    );
    assert_eq!(call(app, entry).await.status, StatusCode::FORBIDDEN);
    assert_eq!(toml(), text);

    // An admin's entry edit keeps the folder; content roots it is not inside are refused.
    let admin_put = |body: Value| {
        request(
            &Method::PUT,
            "/api/admin/vaults/handbook",
            Some(body),
            Some(&admin),
        )
    };
    let outside = call(
        app,
        admin_put(json!({ "path": "../vaults/handbook", "contentRoots": ["docs"] })),
    )
    .await;
    assert_eq!(outside.status, StatusCode::BAD_REQUEST, "{}", outside.text);
    assert!(outside.text.contains("content roots"), "{}", outside.text);
    // Empty = the default, in the first content root.
    let roots = call(
        app,
        admin_put(
            json!({ "path": "../vaults/handbook", "contentRoots": ["docs"], "templates": "" }),
        ),
    )
    .await;
    assert_eq!(roots.status, StatusCode::OK, "{}", roots.text);
    assert!(!toml().contains("templates ="), "{}", toml());
    assert_eq!(listed(owner.clone()).await, "docs/templates");
    let answer = call(app, set(&owner, "meta/t")).await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{}", answer.text);
    assert!(answer.text.contains("content roots"), "{}", answer.text);
    let answer = call(app, set(&admin, "docs/t")).await;
    assert_eq!(answer.json()["templates"], "docs/t", "{}", answer.text);

    // A vault with no such entry.
    let missing = request(
        &Method::PUT,
        "/api/vaults/nope/templates",
        Some(json!({ "templates": "t" })),
        Some(&admin),
    );
    assert_eq!(call(app, missing).await.status, StatusCode::NOT_FOUND);
}

/// A templates folder of slashes only is absolute, not the default: refused on every edit.
#[tokio::test]
async fn a_templates_folder_of_slashes_is_refused_as_absolute() {
    let fixture = team();
    let app = &fixture.app;
    let admin = sign_in(app, "admin").await;
    let toml = || std::fs::read_to_string(fixture.data.join("fluffmind.toml")).unwrap();
    let text = toml();
    for folder in ["/", "///", " / "] {
        for (uri, body) in [
            (
                "/api/vaults/handbook/templates",
                json!({ "templates": folder }),
            ),
            (
                "/api/admin/vaults/handbook",
                json!({ "path": "../vaults/handbook", "templates": folder }),
            ),
        ] {
            let answer = call(app, request(&Method::PUT, uri, Some(body), Some(&admin))).await;
            assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{uri} {folder:?}");
            assert!(answer.text.contains("absolute"), "{}", answer.text);
        }
    }
    assert_eq!(toml(), text);
}

/// Changing only the templates folder keeps the vault open (no reindex, no new snapshotter):
/// a reopen would sweep a stale `.fluffmind-*.tmp`, as a content-roots edit does.
#[tokio::test]
async fn a_templates_edit_does_not_reopen_the_vault() {
    let fixture = team();
    let app = &fixture.app;
    let admin = sign_in(app, "admin").await;
    let stale = fixture.data.join("../vaults/handbook/.fluffmind-stale.tmp");
    let plant = || {
        let file = std::fs::File::create(&stale).unwrap();
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 3600);
        file.set_modified(old).unwrap();
    };
    plant();
    let set = request(
        &Method::PUT,
        "/api/vaults/handbook/templates",
        Some(json!({ "templates": "meta/t" })),
        Some(&admin),
    );
    assert_eq!(call(app, set).await.status, StatusCode::OK);
    assert!(stale.exists(), "the vault was reopened");
    let listed = call(
        app,
        request(&Method::GET, "/api/vaults", None, Some(&admin)),
    )
    .await;
    assert_eq!(listed.json()[0]["templates"], "meta/t", "{}", listed.text);

    // Control: an edit of anything else reopens it.
    let roots = request(
        &Method::PUT,
        "/api/admin/vaults/handbook",
        Some(json!({ "path": "../vaults/handbook", "contentRoots": ["meta"] })),
        Some(&admin),
    );
    let answer = call(app, roots).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    assert!(!stale.exists(), "a content-roots edit reopens the vault");
}

/// An admin entry edit without `templates` answers the folder the file keeps.
#[tokio::test]
async fn an_entry_edit_without_templates_answers_the_kept_folder() {
    let fixture = team();
    let app = &fixture.app;
    let admin = sign_in(app, "admin").await;
    let put = |body: Value| {
        request(
            &Method::PUT,
            "/api/admin/vaults/handbook",
            Some(body),
            Some(&admin),
        )
    };
    let set = call(
        app,
        put(json!({ "path": "../vaults/handbook", "templates": "meta/t/" })),
    )
    .await;
    assert_eq!(set.json()["templates"], "meta/t", "{}", set.text);
    let kept = call(app, put(json!({ "path": "../vaults/handbook" }))).await;
    assert_eq!(kept.status, StatusCode::OK, "{}", kept.text);
    assert_eq!(kept.json()["templates"], "meta/t", "{}", kept.text);
}

/// The same roots are refused in a hand-edited `fluffmind.toml`: the server does not start.
#[tokio::test]
async fn a_config_with_overlapping_or_unsafe_roots_does_not_start() {
    let fixture = team();
    for (extra, why) in [
        (
            "[[vaults]]\nid = \"sub\"\npath = \"../vaults/handbook/sub\"\n",
            "inside vault \"handbook\"",
        ),
        ("[[vaults]]\nid = \"data\"\npath = \".\"\n", "data dir"),
        (
            "[[vaults]]\nid = \"sys\"\npath = \"/etc\"\n",
            "system folder",
        ),
    ] {
        std::fs::create_dir_all(fixture.root.path().join("vaults/handbook/sub")).unwrap();
        std::fs::write(
            fixture.data.join("fluffmind.toml"),
            format!("{TOML}\n{extra}"),
        )
        .unwrap();
        let error = router(Config {
            vaults: load_entries(&fixture.data).unwrap(),
            users: true,
            data_dir: Some(fixture.data.clone()),
            editable_vaults: true,
            ..Default::default()
        })
        .err()
        .unwrap();
        assert!(error.contains(why), "{why}: {error}");
    }
}

#[tokio::test]
async fn the_core_bearer_still_opens_every_vault_of_a_team_core() {
    let fixture = team_with(Some("node-token"));
    let bearer = |uri: &str| {
        Request::get(uri)
            .header(header::AUTHORIZATION, "Bearer node-token")
            .body(Body::empty())
            .unwrap()
    };
    for uri in [
        "/core/v1/vaults/archive/notes",
        "/api/admin/users",
        "/api/notes",
    ] {
        assert_eq!(
            call(&fixture.app, bearer(uri)).await.status,
            StatusCode::OK,
            "{uri}"
        );
    }
    let vaults = call(&fixture.app, bearer("/api/vaults")).await.json();
    assert_eq!(vaults.as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn logins_are_limited_per_account_and_one_guesser_pauses_nobody_else() {
    let fixture = team();
    let app = &fixture.app;
    // Five wrong passwords for one account, each from another address: that account waits.
    for i in 0..5 {
        let answer = login_from(app, &email("reader"), "wrong password", [203, 0, 113, i]).await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
    }
    let locked = login_from(app, &email("reader"), PASSWORD, [198, 51, 100, 9]).await;
    assert_eq!(locked.status, StatusCode::TOO_MANY_REQUESTS);
    // More failures in a minute than the solo ceiling (20), spread over accounts and
    // addresses: the others still sign in.
    let guesses = (0..21u8).map(|i| {
        let app = app.clone();
        tokio::spawn(async move {
            login_from(
                &app,
                &format!("ghost{i}@example.org"),
                "guess guess",
                [192, 0, 2, i],
            )
            .await
            .status
        })
    });
    for guess in guesses {
        assert_eq!(guess.await.unwrap(), StatusCode::UNAUTHORIZED);
    }
    let writer = login_from(app, &email("WRITER"), PASSWORD, [198, 51, 100, 10]).await;
    assert_eq!(writer.status, StatusCode::OK, "email is case-insensitive");
}

const FIREFOX: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:128.0) Gecko/20100101 Firefox/128.0";

/// `fm_session=…` of `who`, signed in from a browser that says `agent`.
async fn sign_in_with(app: &Router, who: &str, agent: &str) -> String {
    let mut request = request(
        &Method::POST,
        "/login",
        Some(json!({ "email": email(who), "password": PASSWORD })),
        None,
    );
    request
        .headers_mut()
        .insert(header::USER_AGENT, agent.parse().unwrap());
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 50000))));
    let answer = call(app, request).await;
    assert_eq!(answer.status, StatusCode::OK, "{who}: {}", answer.text);
    cookie_of(&answer)
}

fn with_peer(mut request: Request<Body>) -> Request<Body> {
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 50000))));
    request
}

async fn status_of(app: &Router, cookie: &str) -> StatusCode {
    call(app, request(&Method::GET, "/api/notes", None, Some(cookie)))
        .await
        .status
}

/// UI-9, Settings → Security (team): a member lists and ends their own sessions, never
/// another account's; a session is named by a random id, nothing derived from its token.
#[tokio::test]
async fn members_list_and_end_their_own_sessions_only() {
    let fixture = team();
    let app = &fixture.app;
    let here = sign_in_with(app, "reader", "Chrome on Mac").await;
    let firefox = sign_in_with(app, "reader", FIREFOX).await;
    let writer = sign_in(app, "writer").await;

    let list = call(
        app,
        request(&Method::GET, "/api/sessions", None, Some(&here)),
    )
    .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    let sessions = list.json();
    let sessions = sessions.as_array().unwrap();
    assert_eq!(sessions.len(), 2, "{sessions:?}");
    let current: Vec<_> = sessions.iter().filter(|s| s["current"] == true).collect();
    assert_eq!(current.len(), 1);
    assert_eq!(current[0]["userAgent"], "Chrome on Mac");
    let other = sessions.iter().find(|s| s["current"] == false).unwrap();
    assert_eq!(other["userAgent"], FIREFOX);
    assert!(other["createdAt"].as_str().unwrap().ends_with('Z'));
    assert!(other["lastSeenAt"].is_string());
    let id = other["id"].as_str().unwrap().to_string();
    assert_eq!(id.len(), 32);
    // Neither the token nor its stored key (SHA-256) shows.
    for cookie in [&here, &firefox] {
        let token = cookie.trim_start_matches("fm_session=");
        let key = format!("{:x}", sha2::Sha256::digest(token.as_bytes()));
        assert!(!list.text.contains(token) && !list.text.contains(&key[..16]));
    }

    // Another account cannot end it.
    let theirs = request(
        &Method::DELETE,
        &format!("/api/sessions/{id}"),
        None,
        Some(&writer),
    );
    assert_eq!(call(app, theirs).await.status, StatusCode::NOT_FOUND);
    assert_eq!(status_of(app, &firefox).await, StatusCode::OK);
    let mine = request(
        &Method::DELETE,
        &format!("/api/sessions/{id}"),
        None,
        Some(&here),
    );
    assert_eq!(call(app, mine).await.status, StatusCode::OK);
    assert_eq!(status_of(app, &firefox).await, StatusCode::UNAUTHORIZED);
    assert_eq!(status_of(app, &here).await, StatusCode::OK);

    // Sign out everywhere: this session too, and the cookie goes.
    let again = sign_in(app, "reader").await;
    let all = call(
        app,
        request(&Method::POST, "/api/sessions/revoke-all", None, Some(&here)),
    )
    .await;
    assert_eq!(all.status, StatusCode::OK);
    assert!(all.headers[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .contains("Max-Age=0"));
    for cookie in [&here, &again] {
        assert_eq!(status_of(app, cookie).await, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(status_of(app, &writer).await, StatusCode::OK);
}

#[tokio::test]
async fn a_member_changes_their_password_with_the_current_one() {
    let fixture = team();
    let app = &fixture.app;
    let here = sign_in(app, "reader").await;
    let elsewhere = sign_in(app, "reader").await;
    let change = |current: &str, password: &str, cookie: &str| {
        with_peer(request(
            &Method::POST,
            "/api/account/password",
            Some(json!({ "current": current, "password": password })),
            Some(cookie),
        ))
    };
    let short = call(app, change(PASSWORD, "short", &here)).await;
    assert_eq!(short.status, StatusCode::BAD_REQUEST);
    let wrong = call(app, change("not it", "a brand new one", &here)).await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
    assert_eq!(wrong.json()["attemptsLeft"], 4);

    let done = call(app, change(PASSWORD, "a brand new one", &here)).await;
    assert_eq!(done.status, StatusCode::OK, "{}", done.text);
    assert_eq!(
        status_of(app, &here).await,
        StatusCode::OK,
        "this one stays"
    );
    assert_eq!(status_of(app, &elsewhere).await, StatusCode::UNAUTHORIZED);
    let old = login_from(app, &email("reader"), PASSWORD, [127, 0, 0, 1]).await;
    assert_eq!(old.status, StatusCode::UNAUTHORIZED);
    let new = login_from(app, &email("reader"), "a brand new one", [127, 0, 0, 1]).await;
    assert_eq!(new.status, StatusCode::OK);

    // Wrong guesses lock the account out like failed logins do.
    let writer = sign_in(app, "writer").await;
    for _ in 0..5 {
        let answer = call(app, change("guess guess", "a brand new one", &writer)).await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED);
    }
    let locked = call(app, change(PASSWORD, "a brand new one", &writer)).await;
    assert_eq!(locked.status, StatusCode::TOO_MANY_REQUESTS);
    let login = login_from(app, &email("writer"), PASSWORD, [198, 51, 100, 7]).await;
    assert_eq!(
        login.status,
        StatusCode::TOO_MANY_REQUESTS,
        "same account key"
    );
}

/// UI-9, Settings → Team: admins list and revoke pending invitations (no link: tokens are
/// stored hashed), give a set-password link, sign a user out everywhere; members get 403.
#[tokio::test]
async fn admins_list_invitations_and_act_on_accounts() {
    let fixture = team();
    let app = &fixture.app;
    let admin = sign_in(app, "admin").await;
    let invite = |body: Value| {
        request(
            &Method::POST,
            "/api/admin/invitations",
            Some(body),
            Some(&admin),
        )
    };
    let team_link = call(
        app,
        invite(json!({ "team": fixture.writers, "vault": "handbook", "role": "write", "expiresInHours": 144 })),
    )
    .await
    .json()["path"]
        .as_str()
        .unwrap()
        .to_string();
    let used = call(app, invite(json!({ "vault": "archive", "role": "read" })))
        .await
        .json()["path"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(accept(app, &used, "joiner").await.status, StatusCode::OK);
    let store = Store::open(&fixture.data).unwrap();
    store
        .create_invitation(Some(fixture.writers), None, None, 1)
        .unwrap();
    let vault_link = call(app, invite(json!({ "vault": "archive", "role": "read" })))
        .await
        .json()["path"]
        .as_str()
        .unwrap()
        .to_string();

    let list = call(
        app,
        request(&Method::GET, "/api/admin/invitations", None, Some(&admin)),
    )
    .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    let pending = list.json();
    let pending = pending.as_array().unwrap().clone();
    assert_eq!(
        pending.len(),
        2,
        "used and expired ones are left out: {pending:?}"
    );
    assert_eq!(pending[0]["vault"], "archive", "newest first");
    assert_eq!(pending[0]["team"], Value::Null);
    let first = &pending[1];
    assert_eq!(first["team"]["name"], "Writers");
    assert_eq!(first["team"]["id"], fixture.writers);
    assert_eq!(
        (first["vault"].clone(), first["role"].clone()),
        (json!("handbook"), json!("write"))
    );
    assert!(first["expiresAt"].as_str().unwrap().ends_with('Z'));
    for link in [&team_link, &vault_link] {
        let token = link.trim_start_matches("/invite/");
        assert!(!list.text.contains(token), "no link in the list");
    }

    let id = first["id"].as_i64().unwrap();
    let revoke = || {
        request(
            &Method::DELETE,
            &format!("/api/admin/invitations/{id}"),
            None,
            Some(&admin),
        )
    };
    assert_eq!(call(app, revoke()).await.status, StatusCode::OK);
    assert_eq!(call(app, revoke()).await.status, StatusCode::NOT_FOUND);
    let page = call(app, request(&Method::GET, &team_link, None, None)).await;
    assert_eq!(page.status, StatusCode::GONE);
    let page = call(app, request(&Method::GET, &vault_link, None, None)).await;
    assert_eq!(page.headers[header::REFERRER_POLICY], "no-referrer");

    // A set-password link for the reader, copied by hand.
    let reader = sign_in(app, "reader").await;
    let link = call(
        app,
        request(
            &Method::POST,
            &format!("/api/admin/users/{}/password-link", fixture.ids["reader"]),
            None,
            Some(&admin),
        ),
    )
    .await;
    assert_eq!(link.status, StatusCode::OK, "{}", link.text);
    let path = link.json()["path"].as_str().unwrap().to_string();
    assert!(path.starts_with("/password/"), "{path}");
    let page = call(app, request(&Method::GET, &path, None, None)).await;
    assert_eq!(page.status, StatusCode::OK);
    assert_eq!(page.headers[header::REFERRER_POLICY], "no-referrer");
    for (uri, status) in [
        ("/api/admin/users/99/password-link", StatusCode::NOT_FOUND),
        ("/api/admin/users/99/sign-out", StatusCode::NOT_FOUND),
    ] {
        let answer = call(app, request(&Method::POST, uri, None, Some(&admin))).await;
        assert_eq!(answer.status, status, "{uri}");
    }

    // Sign the reader out everywhere.
    let out = request(
        &Method::POST,
        &format!("/api/admin/users/{}/sign-out", fixture.ids["reader"]),
        None,
        Some(&admin),
    );
    assert_eq!(call(app, out).await.status, StatusCode::OK);
    assert_eq!(status_of(app, &reader).await, StatusCode::UNAUTHORIZED);
    assert_eq!(status_of(app, &admin).await, StatusCode::OK);

    // A disabled account gets no link.
    store
        .update_user(fixture.ids["outsider"], None, None, Some(true))
        .unwrap();
    let disabled = request(
        &Method::POST,
        &format!("/api/admin/users/{}/password-link", fixture.ids["outsider"]),
        None,
        Some(&admin),
    );
    assert_eq!(call(app, disabled).await.status, StatusCode::CONFLICT);

    // Members, even a vault owner: 403 on every admin route, and no solo lock to change.
    let owner = sign_in(app, "owner").await;
    for (method, uri) in [
        (Method::GET, "/api/admin/invitations".to_string()),
        (Method::DELETE, format!("/api/admin/invitations/{id}")),
        (
            Method::POST,
            format!("/api/admin/users/{}/password-link", fixture.ids["writer"]),
        ),
        (
            Method::POST,
            format!("/api/admin/users/{}/sign-out", fixture.ids["writer"]),
        ),
    ] {
        let answer = call(app, request(&method, &uri, None, Some(&owner))).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    let body = json!({ "mode": "password", "secret": "a new password" });
    for cookie in [&owner, &admin] {
        let lock = request(&Method::PUT, "/api/lock", Some(body.clone()), Some(cookie));
        assert_eq!(call(app, lock).await.status, StatusCode::FORBIDDEN);
    }
}

// --- Device credentials (RS1, ADR-025 § 3) ---------------------------------------------------

/// A device login of `who` named `device`, from `peer`.
async fn device_login(app: &Router, who: &str, password: &str, peer: [u8; 4]) -> Answer {
    let body = json!({ "email": email(who), "password": password, "device": "Laptop" });
    let mut request = request(&Method::POST, "/login", Some(body), None);
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from((peer, 50000))));
    call(app, request).await
}

/// The `fm_device_…` token of `who`.
async fn device_of(app: &Router, who: &str) -> String {
    let answer = device_login(app, who, PASSWORD, [127, 0, 0, 1]).await;
    assert_eq!(answer.status, StatusCode::OK, "{who}: {}", answer.text);
    assert!(answer.headers.get(header::SET_COOKIE).is_none());
    answer.json()["token"].as_str().unwrap().to_string()
}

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

async fn device_stream(app: &Router, token: &str) -> Body {
    let open = bearer(&Method::GET, "/api/events", None, token);
    let response = app.clone().oneshot(open).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    response.into_body()
}

/// A device credential opens the UI vault routes, the caller's pins, `/api/vaults` and
/// `/api/session`, with its account's roles; every other class is 403, even for an admin.
#[tokio::test]
async fn a_device_credential_gets_the_ui_vault_routes_only() {
    let fixture = team();
    let app = &fixture.app;
    let health = call(app, request(&Method::GET, "/health", None, None)).await;
    assert_eq!(health.json()["signIn"], "email-password");
    assert_eq!(health.json()["api"], 2);
    use Class::*;
    for who in ["writer", "admin"] {
        let token = device_of(app, who).await;
        for class in [
            VaultRead, VaultWrite, VaultOwner, Admin, UiRead, UiWrite, Signed,
        ] {
            for (method, uri, body) in routes(class, &format!("device-{who}")) {
                let allowed = matches!(class, UiRead | UiWrite)
                    || uri.ends_with("/prefs/pins")
                    || uri.contains("/templates/files")
                    || uri == "/api/session"
                    || uri == "/api/vaults";
                let answer = call(app, bearer(&method, &uri, body, &token)).await;
                if allowed {
                    assert!(
                        answer.status.is_success(),
                        "{who} {class:?} {method} {uri}: {} {}",
                        answer.status,
                        answer.text
                    );
                } else {
                    assert_eq!(
                        answer.status,
                        StatusCode::FORBIDDEN,
                        "{who} {class:?} {method} {uri}: {}",
                        answer.text
                    );
                }
            }
        }
        for (method, uri) in [
            (Method::GET, "/core/v1/events"),
            (Method::GET, "/api/agent/workspace"),
            (Method::GET, "/api/agent/notes"),
            (Method::POST, "/api/agent/notes"),
            (Method::PATCH, "/api/agent/notes/welcome/frontmatter"),
            (Method::POST, "/api/agent/notes/welcome/move"),
            (Method::GET, "/api/agent/versions?id=welcome"),
            (Method::POST, "/api/agent/versions/1/restore"),
            (Method::POST, "/api/sessions/revoke-all"),
            (Method::GET, "/api/admin/invitations"),
            // ADR-034 § 5: claiming the Git writer is a person's act, never a device's.
            (Method::POST, "/api/vaults/handbook/git/claim"),
        ] {
            let answer = call(app, bearer(&method, uri, None, &token)).await;
            assert_eq!(answer.status, StatusCode::FORBIDDEN, "{who} {method} {uri}");
        }
    }
    // The account's role still applies: a reader's device cannot write.
    let reader = device_of(app, "reader").await;
    let write = bearer(
        &Method::POST,
        "/api/notes",
        Some(json!({ "id": "x", "content": "x" })),
        &reader,
    );
    assert_eq!(call(app, write).await.status, StatusCode::FORBIDDEN);
    for (method, uri) in [
        (Method::POST, "/api/attachments?vault=handbook&name=r.png"),
        (Method::PATCH, "/api/attachments/pic.png?vault=handbook"),
        (Method::DELETE, "/api/attachments/pic.png?vault=handbook"),
    ] {
        let body = json!({ "newPath": "r/pic.png" });
        let answer = call(app, bearer(&method, uri, Some(body), &reader)).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    let handbook = fixture.root.path().join("vaults/handbook");
    assert!(handbook.join("pic.png").exists() && !handbook.join("attachments/r.png").exists());
    // …but reads the vault's attachments (ADR-026 § 8).
    let image = bearer(
        &Method::GET,
        "/api/attachments/pic.png?vault=handbook",
        None,
        &reader,
    );
    let image = call(app, image).await;
    assert_eq!(image.status, StatusCode::OK, "{}", image.text);
    assert_eq!(image.headers[header::CONTENT_TYPE], "image/png");
    // …and its HTML pages (ADR-033), of that vault only.
    for (vault, expected) in [
        ("handbook", StatusCode::OK),
        ("archive", StatusCode::FORBIDDEN),
    ] {
        let uri = format!("/api/pages/page.html?vault={vault}");
        let page = bearer(&Method::GET, &uri, None, &reader);
        assert_eq!(call(app, page).await.status, expected, "{vault}");
    }
    // A page save follows the account's write role too.
    let writer = device_of(app, "writer").await;
    for (token, expected) in [(&reader, StatusCode::FORBIDDEN), (&writer, StatusCode::OK)] {
        let uri = "/api/pages/page.html?vault=handbook";
        let save = bearer(&Method::PUT, uri, Some(page_save()), token);
        assert_eq!(call(app, save).await.status, expected);
    }
    let archive = bearer(
        &Method::GET,
        "/api/attachments/pic.png?vault=archive",
        None,
        &reader,
    );
    assert_eq!(call(app, archive).await.status, StatusCode::FORBIDDEN);
    // ADR-033: no device revokes a public link, even an owner's account; the public GETs are no
    // device route and answer a stranger's 404, never 401 or 403.
    let admin = device_of(app, "admin").await;
    let revoke = bearer(
        &Method::DELETE,
        "/api/vaults/handbook/pages/links/x",
        Some(json!({})),
        &admin,
    );
    assert_eq!(call(app, revoke).await.status, StatusCode::FORBIDDEN);
    for uri in ["/s/unknown", "/s/v/unknown"] {
        for request in [
            bearer(&Method::GET, uri, None, &reader),
            request(&Method::GET, uri, None, None),
        ] {
            assert_eq!(call(app, request).await.status, StatusCode::NOT_FOUND);
        }
    }
    // Never as a cookie.
    let cookie = format!("fm_session={reader}");
    assert_eq!(status_of(app, &cookie).await, StatusCode::UNAUTHORIZED);
}

/// Card A10 (ADR-034 § 6): a device credential reaches the agent routes of `?vault=` while its
/// agent access is on, at its account's role there (at most `write`); never MCP or the token
/// routes, even for an owner.
#[tokio::test]
async fn a_device_credential_reaches_agent_routes_at_its_role() {
    let fixture = team();
    let app = &fixture.app;
    let store = Store::open(&fixture.data).unwrap();
    store.set_agent_enabled("handbook", true).unwrap();
    let read = "/api/agent/notes/welcome?vault=handbook";
    let patch = "/api/agent/notes/welcome/frontmatter?vault=handbook";
    let (writer, reader, owner) = (
        device_of(app, "writer").await,
        device_of(app, "reader").await,
        device_of(app, "owner").await,
    );
    let got = call(app, bearer(&Method::GET, read, None, &reader)).await;
    assert_eq!(got.status, StatusCode::OK, "{}", got.text);
    let hash = got.json()["contentHash"].as_str().unwrap().to_string();
    let body = json!({ "set": { "status": "ready" }, "expectedContentHash": hash });
    // A reader's device cannot change a note; a writer's can.
    let refused = call(
        app,
        bearer(&Method::PATCH, patch, Some(body.clone()), &reader),
    )
    .await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN, "{}", refused.text);
    let text =
        json!({ "content": "---\nstatus: ready\n---\n# welcome\n", "expectedContentHash": hash });
    let written = call(app, bearer(&Method::PUT, read, Some(text), &writer)).await;
    assert_eq!(written.status, StatusCode::OK, "{}", written.text);
    // The owner's device is capped at `write`.
    let workspace = "/api/agent/workspace?vault=handbook";
    let answer = call(app, bearer(&Method::GET, workspace, None, &owner)).await;
    assert_eq!(answer.json()["scope"], "write", "{}", answer.text);
    // `archive`: not granted to the writer; agent access off for the admin.
    let admin = device_of(app, "admin").await;
    let archive = "/api/agent/workspace?vault=archive";
    let answer = call(app, bearer(&Method::GET, archive, None, &writer)).await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);
    let answer = call(app, bearer(&Method::GET, archive, None, &admin)).await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);
    assert_eq!(answer.json()["reason"], "agent-off");
    for (method, uri) in [
        (Method::POST, "/api/mcp?vault=handbook"),
        (Method::GET, "/api/vaults/handbook/agent"),
        (Method::POST, "/api/vaults/handbook/agent/tokens"),
        (Method::GET, "/api/agent/vaults"),
    ] {
        let body = (method == Method::POST).then(|| json!({ "name": "x", "scope": "write" }));
        let answer = call(app, bearer(&method, uri, body, &owner)).await;
        assert_eq!(
            answer.status,
            StatusCode::FORBIDDEN,
            "{method} {uri}: {}",
            answer.text
        );
    }
}

/// Card history-6: what an agent restores is a version of the token's owner, via the agent.
#[tokio::test(flavor = "multi_thread")]
async fn an_agents_restore_is_the_token_owners_version() {
    let fixture = team();
    let app = &fixture.app;
    let issue = |name| {
        let by = email("owner");
        fluffmind_server::agent::issue(&fixture.data, "handbook", Role::Write, name, Some(&by))
            .unwrap()
    };
    // Another token writes, so its text is kept when `bot` restores (ADR-036 § 4).
    let (other, token) = (issue("other"), issue("bot"));
    let note = "/api/agent/notes/welcome";
    let new = json!({ "content": "# welcome\n\nv2\n" });
    let put = call(app, bearer(&Method::PUT, note, Some(new), &other)).await;
    let hash = put.json()["contentHash"].clone();
    let uri = "/api/agent/versions?id=welcome";
    let listed = call(app, bearer(&Method::GET, uri, None, &token)).await;
    // The oldest: the text before the agent's write.
    let versions = listed.json()["versions"].clone();
    let first = versions.as_array().unwrap().last().unwrap()["id"].clone();
    let uri = format!("/api/agent/versions/{first}/restore");
    let body = json!({ "id": "welcome", "expectedContentHash": hash });
    let restored = call(app, bearer(&Method::POST, &uri, Some(body), &token)).await;
    assert_eq!(restored.status, StatusCode::OK, "{}", restored.text);

    let owner: i64 = rusqlite::Connection::open(fixture.data.join("fluffmind.db"))
        .unwrap()
        .query_row(
            "SELECT id FROM user WHERE email = ?1",
            [email("owner")],
            |r| r.get(0),
        )
        .unwrap();
    let (user, via): (i64, String) = rusqlite::Connection::open(fixture.data.join("history.db"))
        .unwrap()
        .query_row(
            "SELECT author_user, via FROM version WHERE id = ?1",
            [restored.json()["version"].as_i64().unwrap()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((user, via.as_str()), (owner, "agent bot"));
}

#[tokio::test]
async fn failed_device_logins_lock_the_account_out_of_the_browser_login() {
    let fixture = team();
    let app = &fixture.app;
    for left in (0..=4).rev() {
        let wrong = device_login(app, "reader", "guess guess", [203, 0, 113, 7]).await;
        assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
        assert_eq!(wrong.json()["attemptsLeft"], left);
    }
    let browser = login_from(app, &email("reader"), PASSWORD, [198, 51, 100, 2]).await;
    assert_eq!(browser.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(browser.json()["retryAfter"].as_u64().is_some());
}

/// The member's session list shows device credentials with their label (Settings → Sessions).
#[tokio::test]
async fn a_members_sessions_list_their_devices() {
    let fixture = team();
    let app = &fixture.app;
    let cookie = sign_in(app, "reader").await;
    let token = device_of(app, "reader").await;
    let list = call(
        app,
        request(&Method::GET, "/api/sessions", None, Some(&cookie)),
    )
    .await;
    let sessions = list.json();
    let device = sessions
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["kind"] == "device")
        .unwrap()
        .clone();
    assert_eq!(device["label"], "Laptop");
    assert_eq!(device["current"], false);
    assert!(!list.text.contains(&token));
    let browser = sessions
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["current"] == true)
        .unwrap();
    assert_eq!(browser["kind"], "browser");
}

/// Every team revoke path ends device credentials and their open event streams; a disabled
/// account's device gets 401 (signed out), not 403.
#[tokio::test]
async fn every_team_revoke_ends_device_credentials_and_their_streams() {
    let fixture = team();
    let app = &fixture.app;
    let admin = sign_in(app, "admin").await;
    let tick = std::time::Duration::from_secs(2);
    let id = |who: &str| fixture.ids[who];

    // One revoke path per account: (who, the call that ends their device).
    let reader_cookie = sign_in(app, "reader").await;
    let writer_cookie = sign_in(app, "writer").await;
    let owner_cookie = sign_in(app, "owner").await;
    let outsider_cookie = sign_in(app, "outsider").await;
    let device_id = |list: &Answer| {
        list.json()
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["kind"] == "device")
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_string()
    };

    // `POST /logout` with the bearer: that credential only.
    let token = device_of(app, "reader").await;
    let other = device_of(app, "reader").await;
    let mut stream = device_stream(app, &token).await;
    let write = request(
        &Method::PUT,
        "/core/v1/vaults/handbook/notes/live",
        Some(json!({ "content": "# live" })),
        Some(&admin),
    );
    assert_eq!(call(app, write).await.status, StatusCode::CREATED);
    let events = next_events(&mut stream, 1, tick).await.unwrap();
    assert_eq!(
        events[0]["noteId"], "live",
        "the stream delivers until revoked"
    );
    let out = call(app, bearer(&Method::POST, "/logout", None, &token)).await;
    assert_eq!(out.status, StatusCode::OK);
    assert!(out.headers.get(header::SET_COOKIE).is_none());
    assert_eq!(device_status(app, &token).await, StatusCode::UNAUTHORIZED);
    assert_eq!(next_events(&mut stream, 1, tick).await, None);
    assert_eq!(device_status(app, &other).await, StatusCode::OK);
    assert_eq!(status_of(app, &reader_cookie).await, StatusCode::OK);

    // `DELETE /api/sessions/{id}` (Settings → Sessions).
    let mut stream = device_stream(app, &other).await;
    let list = call(
        app,
        request(&Method::GET, "/api/sessions", None, Some(&reader_cookie)),
    )
    .await;
    let end = request(
        &Method::DELETE,
        &format!("/api/sessions/{}", device_id(&list)),
        None,
        Some(&reader_cookie),
    );
    assert_eq!(call(app, end).await.status, StatusCode::OK);
    assert_eq!(device_status(app, &other).await, StatusCode::UNAUTHORIZED);
    assert_eq!(next_events(&mut stream, 1, tick).await, None);

    // Sign out everywhere.
    let token = device_of(app, "reader").await;
    let mut stream = device_stream(app, &token).await;
    let all = request(
        &Method::POST,
        "/api/sessions/revoke-all",
        None,
        Some(&reader_cookie),
    );
    assert_eq!(call(app, all).await.status, StatusCode::OK);
    assert_eq!(device_status(app, &token).await, StatusCode::UNAUTHORIZED);
    assert_eq!(next_events(&mut stream, 1, tick).await, None);

    // The member's password change.
    let token = device_of(app, "writer").await;
    let mut stream = device_stream(app, &token).await;
    let change = with_peer(request(
        &Method::POST,
        "/api/account/password",
        Some(json!({ "current": PASSWORD, "password": "a brand new one" })),
        Some(&writer_cookie),
    ));
    assert_eq!(call(app, change).await.status, StatusCode::OK);
    assert_eq!(device_status(app, &token).await, StatusCode::UNAUTHORIZED);
    assert_eq!(next_events(&mut stream, 1, tick).await, None);

    // An admin's "Sign out" of the account.
    let token = device_of(app, "owner").await;
    let mut stream = device_stream(app, &token).await;
    let out = request(
        &Method::POST,
        &format!("/api/admin/users/{}/sign-out", id("owner")),
        None,
        Some(&admin),
    );
    assert_eq!(call(app, out).await.status, StatusCode::OK);
    assert_eq!(device_status(app, &token).await, StatusCode::UNAUTHORIZED);
    assert_eq!(next_events(&mut stream, 1, tick).await, None);
    assert_eq!(
        status_of(app, &owner_cookie).await,
        StatusCode::UNAUTHORIZED
    );

    // A set-password link (a forgotten password) used: the account's old sessions end.
    let token = device_of(app, "reader").await;
    let mut stream = device_stream(app, &token).await;
    let link = request(
        &Method::POST,
        &format!("/api/admin/users/{}/password-link", id("reader")),
        None,
        Some(&admin),
    );
    let path = call(app, link).await.json()["path"]
        .as_str()
        .unwrap()
        .to_string();
    let reset = request(
        &Method::POST,
        &path,
        Some(json!({ "password": "a reset password" })),
        None,
    );
    assert_eq!(call(app, reset).await.status, StatusCode::OK);
    assert_eq!(device_status(app, &token).await, StatusCode::UNAUTHORIZED);
    assert_eq!(next_events(&mut stream, 1, tick).await, None);

    // A disabled account: 401 (the app shows "signed out"), not 403.
    let grant = request(
        &Method::PUT,
        &format!("/api/vaults/handbook/grants/users/{}", id("outsider")),
        Some(json!({ "role": "read" })),
        Some(&admin),
    );
    assert_eq!(call(app, grant).await.status, StatusCode::OK);
    let token = device_of(app, "outsider").await;
    let mut stream = device_stream(app, &token).await;
    let disable = request(
        &Method::PATCH,
        &format!("/api/admin/users/{}", id("outsider")),
        Some(json!({ "disabled": true })),
        Some(&admin),
    );
    assert_eq!(call(app, disable).await.status, StatusCode::OK);
    assert_eq!(device_status(app, &token).await, StatusCode::UNAUTHORIZED);
    assert_eq!(next_events(&mut stream, 1, tick).await, None);
    assert_eq!(
        status_of(app, &outsider_cookie).await,
        StatusCode::UNAUTHORIZED
    );
}

/// ADR-031 § 1 (PRD-050 Q9a, Q10a): the admin's instance switch is the gate, then a vault's
/// owners switch a module (a `network` one included) on their vault only; writers, readers,
/// device credentials and non-admin owners on the instance list get 403. Turning the instance
/// switch off hides the module everywhere and keeps the vault switches.
#[tokio::test]
async fn modules_follow_the_instance_switch_then_the_vault_owners() {
    let fixture = team();
    let app = &fixture.app;
    let toml = || std::fs::read_to_string(fixture.data.join("fluffmind.toml")).unwrap();
    let send = |method: Method, uri: &str, body: Option<Value>, cookie: &str| {
        call(app, request(&method, uri, body, Some(cookie)))
    };
    let on = || Some(json!({ "enabled": true }));
    let off = || Some(json!({ "enabled": false }));
    let switch = "/api/vaults/handbook/modules/test";
    let probe = "/api/vaults/handbook/modules/test/status";
    let admin = sign_in(app, "admin").await;
    let owner = sign_in(app, "owner").await;
    let reader = sign_in(app, "reader").await;

    // An admin sees every module, the shipped ones included: pick the test module.
    let test_of = |list: Value| {
        list.as_array()
            .unwrap()
            .iter()
            .find(|m| m["id"] == "test")
            .cloned()
            .unwrap()
    };
    // The fixture allows the test module; no vault has it yet: its route is absent.
    let module = test_of(send(Method::GET, "/api/modules", None, &admin).await.json());
    assert_eq!(module["network"], true);
    assert_eq!(module["scope"], "vault");
    assert_eq!(module["instance"], true);
    assert_eq!(
        module["vaults"],
        json!({ "handbook": false, "archive": false })
    );
    assert_eq!(module["schema"][1]["type"], "secret");
    // A member sees the vaults they read only.
    let list = send(Method::GET, "/api/modules", None, &reader)
        .await
        .json();
    assert_eq!(list[0]["vaults"], json!({ "handbook": false }));
    assert_eq!(
        send(Method::GET, probe, None, &owner).await.status,
        StatusCode::NOT_FOUND
    );

    // Writers and readers cannot switch; an owner of handbook cannot switch archive, even
    // naming handbook as the UI vault; nor the instance list.
    for who in ["reader", "writer", "outsider"] {
        let cookie = sign_in(app, who).await;
        let answer = send(Method::PUT, switch, on(), &cookie).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{who}");
    }
    for uri in [
        "/api/vaults/archive/modules/test",
        "/api/vaults/archive/modules/test?vault=handbook",
        "/api/admin/modules/test",
    ] {
        let answer = send(Method::PUT, uri, off(), &owner).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{uri}");
    }
    // Device credentials switch nothing, an admin's included.
    for who in ["owner", "admin"] {
        let token = device_of(app, who).await;
        for uri in [switch, "/api/admin/modules/test", "/api/modules"] {
            let method = if uri == "/api/modules" {
                Method::GET
            } else {
                Method::PUT
            };
            let answer = call(app, bearer(&method, uri, on(), &token)).await;
            assert_eq!(answer.status, StatusCode::FORBIDDEN, "{who} {uri}");
        }
    }
    assert!(!toml().contains("modules = ["), "{}", toml());

    // The owner switches it on for handbook, without an admin (Q10a).
    let answer = send(Method::PUT, switch, on(), &owner).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    assert_eq!(answer.json()["vaults"], json!({ "handbook": true }));
    let text = toml();
    assert!(text.contains("modules = [\"test\"]"), "{text}");
    assert!(text.contains("# the team's notes"), "{text}");
    assert_eq!(
        send(Method::GET, probe, None, &owner).await.status,
        StatusCode::OK
    );

    // The admin turns the instance switch off: hidden everywhere, the vault switch kept.
    let answer = send(Method::PUT, "/api/admin/modules/test", off(), &admin).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    assert_eq!(answer.json()["instance"], false);
    let text = toml();
    assert!(text.contains("enabled = []"), "{text}");
    assert!(text.contains("modules = [\"test\"]"), "{text}");
    assert!(text.starts_with("# team instance\n"), "{text}");
    assert_eq!(
        send(Method::GET, probe, None, &owner).await.status,
        StatusCode::NOT_FOUND
    );
    let hidden = send(Method::GET, "/api/modules", None, &owner).await.json();
    assert_eq!(hidden, json!([]));
    let module = test_of(send(Method::GET, "/api/modules", None, &admin).await.json());
    assert_eq!(
        module["vaults"],
        json!({ "handbook": false, "archive": false })
    );
    // Off for the instance: the vault switch is absent.
    assert_eq!(
        send(Method::PUT, switch, on(), &owner).await.status,
        StatusCode::NOT_FOUND
    );

    // On again: the vault switch is back.
    let answer = send(Method::PUT, "/api/admin/modules/test", on(), &admin).await;
    assert_eq!(answer.json()["vaults"]["handbook"], true);
    assert_eq!(
        send(Method::GET, probe, None, &owner).await.status,
        StatusCode::OK
    );
    // Unknown modules and bad bodies.
    for (uri, body, status) in [
        ("/api/admin/modules/nope", on(), StatusCode::NOT_FOUND),
        (
            "/api/vaults/handbook/modules/nope",
            on(),
            StatusCode::NOT_FOUND,
        ),
        (
            "/api/admin/modules/test",
            Some(json!({})),
            StatusCode::BAD_REQUEST,
        ),
        (
            switch,
            Some(json!({ "enabled": "yes" })),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let answer = send(Method::PUT, uri, body, &admin).await;
        assert_eq!(answer.status, status, "{uri}: {}", answer.text);
    }
}

/// Sync targets (ADR-031 § 3, Q6a): the vault's owners configure them; writers read their
/// status and conflicts and run Sync now; readers, outsiders and device credentials get 403.
#[tokio::test]
async fn sync_targets_are_configured_by_owners_and_run_by_writers() {
    let fixture = team();
    let app = &fixture.app;
    let send = |method: Method, uri: &str, body: Option<Value>, cookie: &str| {
        call(app, request(&method, uri, body, Some(cookie)))
    };
    let on = || Some(json!({ "enabled": true }));
    let admin = sign_in(app, "admin").await;
    let owner = sign_in(app, "owner").await;
    send(Method::PUT, "/api/admin/modules/folder", on(), &admin).await;
    let answer = send(
        Method::PUT,
        "/api/vaults/handbook/modules/folder",
        on(),
        &owner,
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    let remote = fixture.root.path().join("remote");
    std::fs::create_dir_all(&remote).unwrap();
    let targets = "/api/vaults/handbook/sync/targets";
    let create = json!({
        "id": "nas", "kind": "folder", "mode": "backup",
        "settings": { "folder": remote.display().to_string() },
    });
    let answer = send(Method::POST, targets, Some(create.clone()), &owner).await;
    assert_eq!(answer.status, StatusCode::CREATED, "{}", answer.text);

    let target = format!("{targets}/nas");
    // Writers read, run and confirm (Sync1, 2026-12-14); a confirm without a plan is a 400.
    let reads = [
        (Method::GET, targets.to_string(), StatusCode::OK),
        (Method::GET, format!("{target}/conflicts"), StatusCode::OK),
        (Method::POST, format!("{target}/run"), StatusCode::OK),
        (
            Method::POST,
            format!("{target}/confirm"),
            StatusCode::BAD_REQUEST,
        ),
        // The vault's key: its recipient only (card sync-5).
        (
            Method::GET,
            "/api/vaults/handbook/sync/key".to_string(),
            StatusCode::OK,
        ),
    ];
    let configures = [
        (Method::POST, targets.to_string()),
        (Method::PATCH, target.clone()),
        (Method::POST, format!("{target}/probe")),
        (Method::DELETE, target.clone()),
        (Method::POST, "/api/vaults/handbook/sync/probe".to_string()),
        (Method::POST, "/api/vaults/handbook/sync/key".to_string()),
        (Method::DELETE, "/api/vaults/handbook/sync/key".to_string()),
    ];
    let body = || Some(json!({}));
    for who in ["reader", "outsider", "writer"] {
        let cookie = sign_in(app, who).await;
        for (method, uri) in &configures {
            let answer = send(method.clone(), uri, body(), &cookie).await;
            assert_eq!(answer.status, StatusCode::FORBIDDEN, "{who} {method} {uri}");
        }
        for (method, uri, status) in &reads {
            let answer = send(method.clone(), uri, body(), &cookie).await;
            if who == "writer" {
                assert_eq!(
                    answer.status, *status,
                    "{who} {method} {uri}: {}",
                    answer.text
                );
            } else {
                assert_eq!(answer.status, StatusCode::FORBIDDEN, "{who} {method} {uri}");
            }
        }
    }
    // A device credential, an owner's included: never.
    let token = device_of(app, "owner").await;
    let reads = reads.map(|(method, uri, _)| (method, uri));
    for (method, uri) in reads.iter().chain(configures.iter()) {
        let answer = call(app, bearer(method, uri, body(), &token)).await;
        assert_eq!(
            answer.status,
            StatusCode::FORBIDDEN,
            "device {method} {uri}"
        );
    }
    // The owner configures.
    let answer = send(
        Method::PATCH,
        &target,
        Some(json!({ "interval": 30 })),
        &owner,
    )
    .await;
    assert_eq!(answer.json()["interval"], 30, "{}", answer.text);
    // Test connection before a save (sync-4): probes the settings given, saves nothing.
    let probe = "/api/vaults/handbook/sync/probe";
    let folder = |path: String| Some(json!({ "kind": "folder", "settings": { "folder": path } }));
    let answer = send(
        Method::POST,
        probe,
        folder(remote.display().to_string()),
        &owner,
    )
    .await;
    assert_eq!(answer.json()["ok"], true, "{}", answer.text);
    let missing = fixture.root.path().join("nowhere").display().to_string();
    let answer = send(Method::POST, probe, folder(missing), &owner).await;
    assert_eq!(answer.json()["ok"], false, "{}", answer.text);
    let edit = Some(
        json!({ "kind": "folder", "target": "nas", "settings": { "folder": remote.display().to_string() } }),
    );
    let answer = send(Method::POST, probe, edit, &owner).await;
    assert_eq!(answer.json()["ok"], true, "{}", answer.text);
    // A secret typed for the test is used, never answered and never stored.
    std::fs::write(remote.join(".password"), "s3cret-typed").unwrap();
    let with = |secret: &str| {
        Some(json!({
            "kind": "folder", "target": "nas",
            "settings": { "folder": remote.display().to_string() },
            "secrets": { "password": secret },
        }))
    };
    let answer = send(Method::POST, probe, with("s3cret-typed"), &owner).await;
    assert_eq!(answer.json()["ok"], true, "{}", answer.text);
    let answer = send(Method::POST, probe, with("wrong"), &owner).await;
    assert_eq!(answer.json()["status"], "signed-out", "{}", answer.text);
    assert!(!answer.text.contains("s3cret-typed"));
    let answer = send(Method::POST, &format!("{target}/probe"), body(), &owner).await;
    assert_eq!(answer.json()["status"], "signed-out", "{}", answer.text);
    let answer = send(Method::GET, targets, None, &owner).await;
    assert_eq!(answer.json()["targets"].as_array().unwrap().len(), 1);
    assert!(!answer.text.contains("s3cret-typed"));
    assert_eq!(
        answer.json()["targets"][0]["secrets"]["password"]["set"],
        false,
        "{}",
        answer.text
    );
    let answer = send(Method::DELETE, &target, body(), &owner).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
}

/// Where a team target may point (ADR-031 § 3, Q11a): a non-admin owner names `https` only and
/// never a local or private address, unless an admin listed the origin; an admin follows the
/// solo rule, and an origin an admin saved keeps that rule until someone else changes it.
#[tokio::test]
async fn sync_target_origins_follow_who_saved_them() {
    let fixture = team();
    let app = &fixture.app;
    let send = |method: Method, uri: &str, body: Option<Value>, cookie: &str| {
        call(app, request(&method, uri, body, Some(cookie)))
    };
    let on = || Some(json!({ "enabled": true }));
    let admin = sign_in(app, "admin").await;
    let owner = sign_in(app, "owner").await;
    send(Method::PUT, "/api/admin/modules/folder", on(), &admin).await;
    send(
        Method::PUT,
        "/api/vaults/handbook/modules/folder",
        on(),
        &owner,
    )
    .await;
    let remote = fixture.root.path().join("remote");
    std::fs::create_dir_all(&remote).unwrap();
    let targets = "/api/vaults/handbook/sync/targets";
    let target = |id: &str, url: &str| {
        Some(json!({
            "id": id, "kind": "folder", "mode": "backup",
            "settings": { "folder": remote.display().to_string(), "url": url },
        }))
    };
    let mut n = 0;
    let mut create = |url: &'static str, who: &'static str| {
        n += 1;
        let (id, body) = (format!("t{n}"), target(&format!("t{n}"), url));
        let cookie = if who == "admin" { &admin } else { &owner };
        async move { (id, send(Method::POST, targets, body, cookie).await) }
    };

    // A non-admin owner: https only, no local or private address (a name is checked on connect).
    for url in [
        "http://10.0.0.5:9000",
        "http://127.0.0.1:9000",
        "https://127.0.0.1:9443",
        "https://192.168.1.10",
        "https://[::ffff:192.168.0.1]",
        "https://100.64.0.7",
    ] {
        let (_, answer) = create(url, "owner").await;
        assert_eq!(
            answer.status,
            StatusCode::BAD_REQUEST,
            "{url}: {}",
            answer.text
        );
    }
    for url in ["https://s3.example.com", "https://localhost:9443"] {
        let (_, answer) = create(url, "owner").await;
        assert_eq!(answer.status, StatusCode::CREATED, "{url}: {}", answer.text);
    }

    // An admin follows the solo rule; the owner may then edit that target, not repoint it.
    let (lan, answer) = create("http://127.0.0.1:9000", "admin").await;
    assert_eq!(answer.status, StatusCode::CREATED, "{}", answer.text);
    let lan = format!("{targets}/{lan}");
    let patch = |settings: Value| Some(json!({ "interval": 15, "settings": settings }));
    let answer = send(Method::PATCH, &lan, patch(json!({})), &owner).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    let answer = send(
        Method::POST,
        &format!("{lan}/probe"),
        Some(json!({})),
        &owner,
    )
    .await;
    assert_eq!(answer.json()["ok"], true, "{}", answer.text);
    let moved = patch(json!({ "url": "http://127.0.0.2:9000" }));
    let answer = send(Method::PATCH, &lan, moved, &owner).await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{}", answer.text);

    // Pointed elsewhere by the owner, its rule is the owner's from then on.
    let answer = send(
        Method::PATCH,
        &lan,
        patch(json!({ "url": "https://s3.example.com" })),
        &owner,
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    let back = patch(json!({ "url": "http://127.0.0.1:9000" }));
    let answer = send(Method::PATCH, &lan, back, &owner).await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{}", answer.text);

    // An origin an admin lists lifts the address check, never the https one.
    let config = fixture.root.path().join("data/fluffmind.toml");
    let mut text = std::fs::read_to_string(&config).unwrap();
    text.push_str("\n[sync]\nallowed_origins = [\"https://10.0.0.5:9000\"]\n");
    std::fs::write(&config, text).unwrap();
    let (_, answer) = create("https://10.0.0.5:9000", "owner").await;
    assert_eq!(answer.status, StatusCode::CREATED, "{}", answer.text);
    let (_, answer) = create("https://10.0.0.5:9001", "owner").await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{}", answer.text);
    let (_, answer) = create("http://10.0.0.5:9000", "owner").await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{}", answer.text);
}

/// Sync2 (owner decision 2026-12-14): an admin validates an origin only by setting the URL
/// itself; an admin saving other fields leaves the recorded rule as it was.
#[tokio::test]
async fn an_admin_validates_an_origin_only_by_setting_its_url() {
    let fixture = team();
    let app = &fixture.app;
    let send = |method: Method, uri: &str, body: Option<Value>, cookie: &str| {
        call(app, request(&method, uri, body, Some(cookie)))
    };
    let on = || Some(json!({ "enabled": true }));
    let admin = sign_in(app, "admin").await;
    let owner = sign_in(app, "owner").await;
    send(Method::PUT, "/api/admin/modules/folder", on(), &admin).await;
    send(
        Method::PUT,
        "/api/vaults/handbook/modules/folder",
        on(),
        &owner,
    )
    .await;
    let remote = fixture.root.path().join("remote");
    std::fs::create_dir_all(&remote).unwrap();
    let db = fixture.root.path().join("data/fluffmind.db");
    let recorded = || {
        rusqlite::Connection::open(&db)
            .unwrap()
            .query_row(
                "SELECT origin, admin FROM sync_origin WHERE vault = 'handbook' AND target = 'nas'",
                [],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?)),
            )
            .unwrap()
    };
    let create = json!({
        "id": "nas", "kind": "folder", "mode": "backup",
        "settings": { "folder": remote.display().to_string(), "url": "https://s3.example.com/a" },
    });
    let answer = send(
        Method::POST,
        "/api/vaults/handbook/sync/targets",
        Some(create),
        &owner,
    )
    .await;
    assert_eq!(answer.status, StatusCode::CREATED, "{}", answer.text);
    let origin = "https://s3.example.com".to_string();
    assert_eq!(recorded(), (origin.clone(), false));

    // Other fields, and the same URL sent again: the owner's rule stays.
    let target = "/api/vaults/handbook/sync/targets/nas";
    for body in [
        json!({ "interval": 30 }),
        json!({ "mode": "backup", "settings": { "url": "https://s3.example.com/a" } }),
    ] {
        let answer = send(Method::PATCH, target, Some(body), &admin).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
        assert_eq!(recorded(), (origin.clone(), false));
    }

    // The admin sets the URL (same origin, another path): validated.
    let moved = json!({ "settings": { "url": "https://s3.example.com/b" } });
    let answer = send(Method::PATCH, target, Some(moved), &admin).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    assert_eq!(recorded(), (origin.clone(), true));

    // The owner's later save of other fields keeps the admin's rule.
    let answer = send(
        Method::PATCH,
        target,
        Some(json!({ "interval": 10 })),
        &owner,
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    assert_eq!(recorded(), (origin, true));
}

async fn send(
    app: &Router,
    method: Method,
    uri: &str,
    body: Option<Value>,
    cookie: &str,
) -> Answer {
    call(app, request(&method, uri, body, Some(cookie))).await
}

/// ADR-036 § 6, 9: readers only look into Recently deleted; writers delete, for good too,
/// restore and remove entries.
#[tokio::test]
async fn recently_deleted_is_read_by_readers_and_changed_by_writers() {
    let fixture = team();
    let app = &fixture.app;
    let reader = sign_in(app, "reader").await;
    let writer = sign_in(app, "writer").await;
    let note = "/api/notes/welcome?vault=handbook";
    let list_uri = "/api/trash?vault=handbook";

    let permanent = Some(json!({ "permanent": true }));
    let denied = send(app, Method::DELETE, note, permanent, &reader).await;
    assert_eq!(denied.status, StatusCode::FORBIDDEN);
    let deleted = send(app, Method::DELETE, note, Some(json!({})), &writer).await;
    assert_eq!(deleted.status, StatusCode::OK, "{}", deleted.text);
    let list = send(app, Method::GET, list_uri, None, &reader).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    let id = list.json()["entries"][0]["id"].clone();

    for (method, path) in [
        (Method::POST, format!("/api/trash/{id}/restore")),
        (Method::DELETE, format!("/api/trash/{id}")),
        (Method::POST, "/api/trash/empty".into()),
    ] {
        let uri = format!("{path}?vault=handbook");
        let answer = send(app, method, &uri, Some(json!({})), &reader).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{uri}");
    }
    let uri = format!("/api/trash/{id}?vault=handbook");
    let gone = send(app, Method::DELETE, &uri, Some(json!({})), &writer).await;
    assert_eq!(gone.status, StatusCode::OK, "{}", gone.text);
    let uri = "/api/trash/empty?vault=handbook";
    let emptied = send(app, Method::POST, uri, Some(json!({})), &writer).await;
    assert_eq!(emptied.status, StatusCode::OK, "{}", emptied.text);
}

/// ADR-036 § 7, 9: a restore is the restorer's write (Alice's unversioned text is kept as hers),
/// readers only read, and deleting history is the owners' (PRD-054 H8 b).
#[tokio::test]
async fn history_restore_is_the_callers_write_and_deleting_it_is_the_owners() {
    let fixture = team();
    let app = &fixture.app;
    let reader = sign_in(app, "reader").await;
    let writer = sign_in(app, "writer").await;
    let owner = sign_in(app, "owner").await;
    // Alice (the writer) saves over the file's first text, which the store keeps as `outside`.
    let saved = send(
        app,
        Method::PUT,
        "/api/notes/welcome?vault=handbook",
        Some(json!({ "content": "alice\n" })),
        &writer,
    )
    .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    let alice_hash = saved.json()["contentHash"].as_str().unwrap().to_string();
    let restore_body = json!({ "expectedContentHash": alice_hash });
    let restore_uri = "/api/history/1/restore?vault=handbook";

    let list_uri = "/api/history?id=welcome&vault=handbook";
    let list = send(app, Method::GET, list_uri, None, &reader).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    assert_eq!(list.json()["versions"][0]["id"], 1);
    assert_eq!(list.json()["versions"][0]["via"], "outside");
    let denied = send(
        app,
        Method::POST,
        restore_uri,
        Some(restore_body.clone()),
        &reader,
    )
    .await;
    assert_eq!(denied.status, StatusCode::FORBIDDEN);

    // Bob (the owner) restores during Alice's open session.
    let restored = send(
        app,
        Method::POST,
        restore_uri,
        Some(restore_body.clone()),
        &owner,
    )
    .await;
    assert_eq!(restored.status, StatusCode::OK, "{}", restored.text);
    let file = fixture.root.path().join("vaults/handbook/welcome.md");
    assert_eq!(std::fs::read_to_string(file).unwrap(), "# welcome\n");
    let list = send(app, Method::GET, list_uri, None, &reader).await;
    let versions = list.json()["versions"].as_array().unwrap().clone();
    // Bob's restore, Alice's kept text, the outside text (no author): names are pseudonyms.
    let labels: Vec<&Value> = versions.iter().map(|v| &v["label"]).collect();
    assert_eq!(labels, [&json!("restored 1"), &Value::Null, &Value::Null]);
    let names: Vec<&Value> = versions.iter().map(|v| &v["author"]["name"]).collect();
    assert!(names[0].is_string() && names[1].is_string() && names[2].is_null());
    assert_ne!(names[0], names[1]);
    let alices = versions[1]["id"].as_i64().unwrap();
    let uri = format!("/api/history/{alices}?vault=handbook");
    let text = send(app, Method::GET, &uri, None, &reader).await;
    assert_eq!(text.json()["text"], "alice\n");
    // A version of another vault is a 404 (the admin reads both vaults).
    let admin = sign_in(app, "admin").await;
    let other = format!("/api/history/{alices}?vault=archive");
    let answer = send(app, Method::GET, &other, None, &admin).await;
    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    // A stale hash is a 409 that names the current one.
    let stale = send(app, Method::POST, restore_uri, Some(restore_body), &owner).await;
    assert_eq!(stale.status, StatusCode::CONFLICT);
    assert_eq!(stale.json()["reason"], "conflict");
    assert!(stale.json()["contentHash"].is_string());

    // Only an owner deletes: the writer and the reader meet 403, the owner 200.
    for cookie in [&reader, &writer] {
        for uri in [
            "/api/history/1?vault=handbook",
            "/api/history?id=welcome&vault=handbook",
        ] {
            let answer = send(app, Method::DELETE, uri, Some(json!({})), cookie).await;
            assert_eq!(answer.status, StatusCode::FORBIDDEN, "{uri}");
        }
    }
    let uri = "/api/history/1?vault=handbook";
    let one = send(app, Method::DELETE, uri, Some(json!({})), &owner).await;
    assert_eq!(one.status, StatusCode::OK, "{}", one.text);
    let gone = send(app, Method::GET, uri, None, &owner).await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
    let uri = "/api/history?id=welcome&vault=handbook";
    let clear = send(app, Method::DELETE, uri, Some(json!({})), &owner).await;
    assert_eq!(clear.json()["removed"], 2);
    let none = send(app, Method::GET, list_uri, None, &owner).await;
    assert_eq!(none.json()["versions"], json!([]));
}
