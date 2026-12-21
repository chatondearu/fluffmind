//! Agents (PLAN-043 R6): the MCP tools (the Node handler tests, `apps/web/server/mcp/
//! handlers.test.ts`, ported), the vault guards every tool goes through, per-vault tokens and
//! their scopes, the agent REST API and MCP over HTTP.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use fluffmind_server::auth::{hash_secret, Lock, Secret, Store};
use fluffmind_server::config::{load_entries, VaultEntry};
use fluffmind_server::mcp::{tools, Mcp, MAX_OUTPUT};
use fluffmind_server::server::{router, Config};
use fluffmind_server::team::{bootstrap_admin, Role, Subject};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

const PASSWORD: &str = "correct horse battery";

fn sha256(text: &str) -> String {
    fluffmind_server::vault::content_hash(text)
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

fn write(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

/// The Node fixture: alpha links to beta.
fn vault() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "alpha.md", "# Alpha\n\nLink to [[beta]].\n");
    write(dir.path(), "beta.md", "# Beta\n\nBacklink target.\n");
    dir
}

fn entry(id: &str, path: &Path) -> VaultEntry {
    VaultEntry {
        id: id.into(),
        path: path.to_path_buf(),
        ..Default::default()
    }
}

/// The stdio server (`fluffmind mcp`) without its transport.
fn mcp_with(entry: VaultEntry, scope: Role) -> Mcp {
    let id = entry.id.clone();
    Mcp::for_vault(
        Config {
            vaults: vec![entry],
            ..Default::default()
        },
        &id,
        scope,
    )
    .unwrap()
}

fn mcp(root: &Path, scope: Role) -> Mcp {
    mcp_with(entry("default", root), scope)
}

// --- Node handler tests, ported ---------------------------------------------------------------

#[tokio::test]
async fn search_notes_matches_title_and_id() {
    let dir = vault();
    let results = mcp(dir.path(), Role::Write)
        .call("search_notes", json!({ "query": "alpha" }))
        .await;
    assert_eq!(results, Ok(json!([{ "id": "alpha", "title": "Alpha" }])));
}

#[tokio::test]
async fn read_note_returns_markdown_content() {
    let dir = vault();
    let note = mcp(dir.path(), Role::Write)
        .call("read_note", json!({ "id": "beta" }))
        .await
        .unwrap();
    assert_eq!(note["title"], "Beta");
    assert!(note["content"]
        .as_str()
        .unwrap()
        .contains("Backlink target."));
}

#[tokio::test]
async fn list_backlinks_resolves_wikilinks() {
    let dir = vault();
    let backlinks = mcp(dir.path(), Role::Write)
        .call("list_backlinks", json!({ "id": "beta" }))
        .await;
    assert_eq!(backlinks, Ok(json!([{ "id": "alpha", "title": "Alpha" }])));
}

#[tokio::test]
async fn get_graph_returns_nodes_and_edges() {
    let dir = vault();
    let graph = mcp(dir.path(), Role::Write)
        .call("get_graph", json!({}))
        .await
        .unwrap();
    let mut ids: Vec<&str> = graph["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap())
        .collect();
    ids.sort();
    assert_eq!(ids, ["alpha", "beta"]);
    assert_eq!(
        graph["edges"],
        json!([{ "source": "alpha", "target": "beta" }])
    );
}

#[tokio::test]
async fn write_note_persists_content() {
    let dir = vault();
    let mcp = mcp(dir.path(), Role::Write);
    let written = mcp
        .call(
            "write_note",
            json!({ "id": "gamma", "content": "# Gamma\n\nCreated via MCP.\n" }),
        )
        .await;
    let hash = sha256("# Gamma\n\nCreated via MCP.\n");
    assert_eq!(
        written,
        Ok(json!({ "id": "gamma", "committed": false, "pushed": false, "contentHash": hash }))
    );
    let note = mcp
        .call("read_note", json!({ "id": "gamma" }))
        .await
        .unwrap();
    assert!(note["content"]
        .as_str()
        .unwrap()
        .contains("Created via MCP."));
}

#[tokio::test]
async fn write_note_rejects_read_only_scope() {
    let dir = vault();
    let mcp = mcp(dir.path(), Role::Read);
    for (tool, args) in [
        (
            "write_note",
            json!({ "id": "gamma", "content": "# nope\n" }),
        ),
        ("create_task", json!({ "text": "nope" })),
    ] {
        let error = mcp.call(tool, args).await.unwrap_err();
        assert!(
            error.to_lowercase().contains("read-only"),
            "{tool}: {error}"
        );
    }
    assert!(!dir.path().join("gamma.md").exists());
    assert!(!dir.path().join("inbox").exists());
}

#[tokio::test]
async fn content_root_violations_are_a_stable_tool_error() {
    let dir = vault();
    let mut entry = entry("default", dir.path());
    entry.content_roots = vec!["foam".into()];
    let error = mcp_with(entry, Role::Write)
        .call("write_note", json!({ "id": "outside", "content": "x" }))
        .await
        .unwrap_err();
    assert!(
        error.contains("outside configured content roots"),
        "{error}"
    );
    assert!(!dir.path().join("outside.md").exists());
}

#[tokio::test]
async fn create_task_appends_a_checkbox_to_the_default_inbox_note() {
    let dir = vault();
    let mcp = mcp(dir.path(), Role::Write);
    let created = mcp.call("create_task", json!({ "text": "Ship MCP" })).await;
    assert_eq!(
        created,
        Ok(json!({ "noteId": "inbox/tasks", "content": "# Tasks\n\n- [ ] Ship MCP\n" }))
    );
    let note = mcp
        .call("read_note", json!({ "id": "inbox/tasks" }))
        .await
        .unwrap();
    assert!(note["content"].as_str().unwrap().contains("- [ ] Ship MCP"));

    // A second task goes below; the note keeps its frontmatter.
    write(
        dir.path(),
        "todo.md",
        "---\nowner: ann\n---\n# Todo\n\n- [ ] one\n",
    );
    mcp.call("create_task", json!({ "text": " two ", "note_id": "todo" }))
        .await
        .unwrap();
    let raw = std::fs::read_to_string(dir.path().join("todo.md")).unwrap();
    assert!(raw.starts_with("---\nowner: ann\n---\n"), "{raw}");
    assert!(raw.ends_with("- [ ] one\n- [ ] two\n"), "{raw}");
}

#[tokio::test]
async fn get_workspace_returns_identity_scope_and_content_roots() {
    let dir = vault();
    let workspace = mcp(dir.path(), Role::Write)
        .call("get_workspace", json!({}))
        .await;
    assert_eq!(
        workspace,
        Ok(json!({
            "id": "default",
            "name": "default",
            "slug": "default",
            "scope": "write",
            "mcpEnabled": true,
            "contentRoots": [],
        }))
    );
}

/// `fluffmind mcp --vault <folder>`: newline-delimited JSON-RPC on stdin/stdout.
#[test]
fn the_binary_serves_mcp_over_stdio() {
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};

    let dir = vault();
    // Not the vault: a vault may not be the home folder.
    let home = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_fluffmind"))
        .args(["mcp", "--vault"])
        .arg(dir.path())
        .env_clear()
        .env("HOME", home.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut rpc = |id: u64, method: &str, params: Value| -> Value {
        let line = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        writeln!(stdin, "{line}").unwrap();
        if method == "initialize" {
            writeln!(
                stdin,
                r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#
            )
            .unwrap();
        }
        loop {
            let mut answer = String::new();
            assert!(stdout.read_line(&mut answer).unwrap() > 0, "stdout closed");
            let answer: Value = serde_json::from_str(&answer).unwrap();
            if answer["id"] == id {
                return answer;
            }
        }
    };
    let init = rpc(
        1,
        "initialize",
        json!({ "protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": { "name": "t", "version": "1" } }),
    );
    assert_eq!(init["result"]["serverInfo"]["name"], "fluffmind");
    let list = rpc(2, "tools/list", json!({}));
    assert_eq!(
        list["result"]["tools"].as_array().unwrap().len(),
        tools().len()
    );
    let written = rpc(
        3,
        "tools/call",
        json!({ "name": "write_note", "arguments": { "id": "gamma", "content": "# Gamma\n\n[[beta]]\n" } }),
    );
    assert_eq!(written["result"]["isError"], false, "{written}");
    let backlinks = rpc(
        4,
        "tools/call",
        json!({ "name": "list_backlinks", "arguments": { "id": "beta" } }),
    );
    let text = backlinks["result"]["content"][0]["text"].as_str().unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(text).unwrap(),
        json!([{ "id": "alpha", "title": "Alpha" }, { "id": "gamma", "title": "Gamma" }])
    );
    drop(stdin);
    assert!(child.wait().unwrap().success(), "exits when stdin closes");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("gamma.md")).unwrap(),
        "# Gamma\n\n[[beta]]\n"
    );
}

// --- Guards -----------------------------------------------------------------------------------

#[tokio::test]
async fn bad_arguments_are_tool_errors() {
    let dir = vault();
    let mcp = mcp(dir.path(), Role::Write);
    for (tool, args) in [
        ("search_notes", json!({})),
        ("search_notes", json!({ "query": "" })),
        ("search_notes", json!({ "query": "a", "limit": 0 })),
        ("search_notes", json!({ "query": "a", "limit": 101 })),
        ("search_notes", json!({ "query": "a", "limit": "5" })),
        ("read_note", json!({ "id": 3 })),
        ("write_note", json!({ "id": "x" })),
        ("create_task", json!({ "text": "   " })),
        ("nope", json!({})),
    ] {
        assert!(mcp.call(tool, args.clone()).await.is_err(), "{tool} {args}");
    }
}

/// Path traversal, absolute paths, symlinks out of the vault: no tool reads or writes
/// outside the root.
#[tokio::test]
async fn every_tool_stays_inside_the_vault() {
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "secret.md", "# Outside secret\n");
    let dir = vault();
    let mut ids = vec![
        "../outside",
        "a/../../b",
        "/etc/passwd",
        "a\\b",
        "x.md",
        "a//b",
    ];
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(outside.path(), dir.path().join("link")).unwrap();
        ids.push("link/secret");
        ids.push("link/new");
    }
    let mcp = mcp(dir.path(), Role::Write);
    for id in ids {
        for (tool, args) in [
            ("read_note", json!({ "id": id })),
            ("write_note", json!({ "id": id, "content": "pwned" })),
            ("list_backlinks", json!({ "id": id })),
            ("create_task", json!({ "text": "pwned", "note_id": id })),
        ] {
            match mcp.call(tool, args).await {
                // A note that is not indexed has no backlinks: that leaks nothing.
                Ok(value) => assert_eq!((tool, value), ("list_backlinks", json!([])), "{id}"),
                Err(error) => assert!(!error.contains("Outside secret"), "{tool} {id}"),
            }
        }
    }
    let hits = mcp
        .call("search_notes", json!({ "query": "secret" }))
        .await
        .unwrap();
    assert_eq!(hits, json!([]), "the index does not follow the symlink");
    let names: Vec<_> = std::fs::read_dir(outside.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["secret.md"], "nothing written outside");
    assert_eq!(
        std::fs::read_to_string(outside.path().join("secret.md")).unwrap(),
        "# Outside secret\n"
    );
    assert!(!dir.path().parent().unwrap().join("outside.md").exists());
}

/// Frontmatter is data: a `---js` block is never run (the note is skipped, as a parse error),
/// a block nested past the depth cap is refused, and neither takes the vault down.
#[tokio::test]
async fn frontmatter_is_never_run_and_its_depth_is_capped() {
    let dir = vault();
    let evil = "---js\n{ title: require('fs').writeFileSync('pwned', 'x') }\n---\n# Evil\n";
    write(dir.path(), "evil.md", evil);
    let deep = format!(
        "---\nx: {}{}\n---\n# Deep\n",
        "[".repeat(500),
        "]".repeat(500)
    );
    write(dir.path(), "deep.md", &deep);
    let mcp = mcp(dir.path(), Role::Write);
    for id in ["evil", "deep"] {
        let error = mcp
            .call("read_note", json!({ "id": id }))
            .await
            .unwrap_err();
        assert_eq!(error, format!("Note not found: {id}"));
        // A task cannot drop the frontmatter it cannot read.
        assert!(mcp
            .call("create_task", json!({ "text": "t", "note_id": id }))
            .await
            .is_err());
    }
    assert_eq!(
        std::fs::read_to_string(dir.path().join("evil.md")).unwrap(),
        evil
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("deep.md")).unwrap(),
        deep
    );
    assert!(!dir.path().join("pwned").exists());
    // The other notes still answer.
    let hits = mcp
        .call("search_notes", json!({ "query": "a" }))
        .await
        .unwrap();
    assert_eq!(hits.as_array().unwrap().len(), 2, "{hits}");
}

// --- HTTP: tokens, REST, MCP ------------------------------------------------------------------

struct Fixture {
    _root: tempfile::TempDir,
    root: PathBuf,
    app: Router,
}

/// A solo instance locked with a password, vaults `a` and `b` (the note `only-b` lives in b).
fn solo() -> Fixture {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().to_path_buf();
    write(&path, "a/alpha.md", "# Alpha\n\nLink to [[beta]].\n");
    write(&path, "a/beta.md", "# Beta\n");
    write(&path, "b/only-b.md", "# Only in b\n");
    let data = path.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let lock = Lock::new(Secret::Password, PASSWORD).unwrap();
    let toml = format!("[auth]\nmode = \"password\"\nhash = \"{}\"\n", lock.hash);
    std::fs::write(data.join("fluffmind.toml"), toml).unwrap();
    let app = router(Config {
        vaults: vec![entry("a", &path.join("a")), entry("b", &path.join("b"))],
        lock: Some(lock),
        data_dir: Some(data),
        // No session ends by itself during a test (versions would appear on their own).
        snapshot_idle: std::time::Duration::from_secs(300),
        ..Default::default()
    })
    .unwrap();
    Fixture {
        _root: root,
        root: path,
        app,
    }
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

/// From client `peer`; `auth` is a cookie (`fm_session=…`) or a bearer token.
fn request(
    method: &Method,
    uri: &str,
    body: Option<Value>,
    auth: Option<&str>,
    peer: u8,
) -> Request<Body> {
    let mut builder = Request::builder()
        .method(method.clone())
        .uri(uri)
        .header(header::HOST, "127.0.0.1:8788");
    if method != Method::GET {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    match auth {
        Some(cookie) if cookie.starts_with("fm_session=") => {
            builder = builder.header(header::COOKIE, cookie)
        }
        Some(token) => builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}")),
        None => {}
    }
    if uri.starts_with("/api/mcp") {
        builder = builder.header(header::ACCEPT, "application/json, text/event-stream");
    }
    let mut request = builder
        .body(body.map_or_else(Body::empty, |b| Body::from(b.to_string())))
        .unwrap();
    request
        .extensions_mut()
        .insert(ConnectInfo(SocketAddr::from(([10, 0, 0, peer], 50000))));
    request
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

async fn get(app: &Router, uri: &str, auth: &str) -> Answer {
    call(app, request(&Method::GET, uri, None, Some(auth), 1)).await
}

async fn send(app: &Router, method: Method, uri: &str, body: Value, auth: &str) -> Answer {
    call(app, request(&method, uri, Some(body), Some(auth), 1)).await
}

/// Signs in with `body` and returns the session cookie.
async fn sign_in(app: &Router, body: Value) -> String {
    let response = app
        .clone()
        .oneshot(request(&Method::POST, "/login", Some(body), None, 1))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let set = response.headers()[header::SET_COOKIE].to_str().unwrap();
    set.split(';').next().unwrap().to_string()
}

async fn session(app: &Router) -> String {
    sign_in(app, json!({ "secret": PASSWORD })).await
}

/// Turns agent access on for `vault` and creates a token of `scope`.
async fn token(app: &Router, cookie: &str, vault: &str, scope: &str) -> String {
    let on = send(
        app,
        Method::PATCH,
        &format!("/api/vaults/{vault}/agent"),
        json!({ "agentEnabled": true }),
        cookie,
    )
    .await;
    assert_eq!(on.status, StatusCode::OK, "{}", on.text);
    let created = send(
        app,
        Method::POST,
        &format!("/api/vaults/{vault}/agent/tokens"),
        json!({ "name": format!("{scope} agent"), "scope": scope }),
        cookie,
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    created.json()["token"].as_str().unwrap().to_string()
}

async fn mcp_call(app: &Router, token: &str, method: &str, params: Value) -> Answer {
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    send(app, Method::POST, "/api/mcp", body, token).await
}

#[tokio::test]
async fn the_rest_api_answers_like_node() {
    let fixture = solo();
    let app = &fixture.app;
    let cookie = session(app).await;
    let token = token(app, &cookie, "a", "write").await;

    let workspace = get(app, "/api/agent/workspace", &token).await;
    assert_eq!(workspace.json()["id"], "a");
    assert_eq!(workspace.json()["scope"], "write");
    let hits = get(app, "/api/agent/notes/search?q=alp&limit=5", &token).await;
    assert_eq!(hits.json(), json!([{ "id": "alpha", "title": "Alpha" }]));
    let note = get(app, "/api/agent/notes/beta", &token).await;
    assert_eq!(note.json()["title"], "Beta");
    let backlinks = get(app, "/api/agent/notes/beta/backlinks", &token).await;
    assert_eq!(
        backlinks.json(),
        json!([{ "id": "alpha", "title": "Alpha" }])
    );
    let missing = get(app, "/api/agent/notes/nope", &token).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    assert_eq!(missing.json()["error"], "Note not found: nope");
    let graph = get(app, "/api/agent/graph", &token).await;
    assert_eq!(graph.json()["edges"].as_array().unwrap().len(), 1);

    let put = send(
        app,
        Method::PUT,
        "/api/agent/notes/dir/new%20note",
        json!({ "content": "# New\n" }),
        &token,
    )
    .await;
    assert_eq!(
        put.json(),
        json!({ "committed": false, "pushed": false, "contentHash": sha256("# New\n") })
    );
    assert_eq!(
        std::fs::read_to_string(fixture.root.join("a/dir/new note.md")).unwrap(),
        "# New\n"
    );
    let task = send(
        app,
        Method::POST,
        "/api/agent/tasks",
        json!({ "content": "Ship it", "noteId": "inbox/tasks" }),
        &token,
    )
    .await;
    assert_eq!(task.json()["noteId"], "inbox/tasks");
    let bad = send(app, Method::PUT, "/api/agent/notes/x", json!({}), &token).await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_read_token_cannot_write() {
    let fixture = solo();
    let app = &fixture.app;
    let cookie = session(app).await;
    let read = token(app, &cookie, "a", "read").await;

    assert_eq!(
        get(app, "/api/agent/notes/alpha", &read).await.status,
        StatusCode::OK
    );
    let put = send(
        app,
        Method::PUT,
        "/api/agent/notes/alpha",
        json!({ "content": "pwned" }),
        &read,
    )
    .await;
    assert_eq!(put.status, StatusCode::FORBIDDEN, "{}", put.text);
    assert!(put.text.contains("read-only"));
    let task = send(
        app,
        Method::POST,
        "/api/agent/tasks",
        json!({ "content": "x" }),
        &read,
    )
    .await;
    assert_eq!(task.status, StatusCode::FORBIDDEN);
    let hash = sha256("# Alpha\n\nLink to [[beta]].\n");
    for (method, uri, body) in [
        (
            Method::POST,
            "/api/agent/notes",
            json!({ "id": "new", "content": "x" }),
        ),
        (
            Method::PATCH,
            "/api/agent/notes/alpha/frontmatter",
            json!({ "set": { "a": 1 }, "expectedContentHash": hash }),
        ),
        (
            Method::POST,
            "/api/agent/notes/alpha/move",
            json!({ "to": "moved" }),
        ),
    ] {
        let answer = send(app, method.clone(), uri, body, &read).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{method} {uri}");
        assert!(answer.text.contains("read-only"), "{}", answer.text);
    }
    // Reads still answer.
    let listed = get(app, "/api/agent/notes", &read).await;
    assert_eq!(listed.json()["notes"].as_array().unwrap().len(), 2);
    for (name, arguments) in [
        ("write_note", json!({ "id": "alpha", "content": "pwned" })),
        ("create_task", json!({ "text": "x" })),
        ("create_note", json!({ "id": "new" })),
        (
            "patch_frontmatter",
            json!({ "id": "alpha", "set": { "a": 1 }, "expected_content_hash": hash }),
        ),
        ("move_note", json!({ "id": "alpha", "to": "moved" })),
    ] {
        let answer = mcp_call(
            app,
            &read,
            "tools/call",
            json!({ "name": name, "arguments": arguments }),
        )
        .await;
        let result = &answer.json()["result"];
        assert_eq!(result["isError"], true, "{name}: {}", answer.text);
        assert!(result["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("read-only"));
    }
    let alpha = std::fs::read_to_string(fixture.root.join("a/alpha.md")).unwrap();
    assert_eq!(alpha, "# Alpha\n\nLink to [[beta]].\n");
    assert!(!fixture.root.join("a/inbox").exists());
    assert!(!fixture.root.join("a/new.md").exists() && !fixture.root.join("a/moved.md").exists());
}

// --- Agent API 3: note versions (ADR-036 § 10, card history-6) --------------------------------

/// The JSON an MCP tool answered (`isError` false).
async fn mcp_tool(app: &Router, token: &str, name: &str, arguments: Value) -> Value {
    let params = json!({ "name": name, "arguments": arguments });
    let answer = mcp_call(app, token, "tools/call", params).await;
    let result = &answer.json()["result"];
    assert_eq!(result["isError"], false, "{name}: {}", answer.text);
    serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn versions_are_listed_and_restored_at_the_tokens_scope() {
    let fixture = solo();
    let (app, root) = (&fixture.app, &fixture.root);
    let cookie = session(app).await;
    let read_token = token(app, &cookie, "a", "read").await;
    let token = token(app, &cookie, "a", "write").await;
    // The owner's save keeps the text it replaces as a version (the token's own unversioned
    // text would not be kept, ADR-036 § 4).
    let new = json!({ "content": "# Beta\n\nv2\n" });
    let put = send(app, Method::PUT, "/api/notes/beta?vault=a", new, &cookie).await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.text);
    let hash = put.json()["contentHash"].as_str().unwrap().to_string();

    let listed = get(app, "/api/agent/versions?id=beta", &read_token).await;
    assert_eq!(listed.status, StatusCode::OK, "{}", listed.text);
    let first = listed.json()["versions"][0]["id"].as_i64().unwrap();
    assert_eq!(listed.json()["versions"][0]["hash"], sha256("# Beta\n"));
    let over_mcp = mcp_tool(app, &read_token, "list_versions", json!({ "id": "beta" })).await;
    assert_eq!(over_mcp, listed.json());
    for uri in [
        "/api/agent/versions",
        "/api/agent/versions?id=beta&limit=0",
        "/api/agent/versions?id=beta&before=x",
    ] {
        let bad = get(app, uri, &token).await;
        assert_eq!(bad.status, StatusCode::BAD_REQUEST, "{uri}");
    }

    let restore = |version: i64, id: &str, hash: &str, token: &str| {
        let uri = format!("/api/agent/versions/{version}/restore");
        let body = json!({ "id": id, "expectedContentHash": hash });
        let token = token.to_string();
        async move { send(app, Method::POST, &uri, body, &token).await }
    };
    let refused = restore(first, "beta", &hash, &read_token).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN, "{}", refused.text);
    let arguments = json!({ "id": "beta", "version": first, "expected_content_hash": hash });
    let params = json!({ "name": "restore_version", "arguments": arguments });
    let refused = mcp_call(app, &read_token, "tools/call", params).await;
    assert!(refused.text.contains("read-only"), "{}", refused.text);
    let stale = restore(first, "beta", &sha256("other"), &token).await;
    assert_eq!(stale.status, StatusCode::CONFLICT, "{}", stale.text);
    assert_eq!(stale.json()["reason"], "conflict");
    assert_eq!(stale.json()["contentHash"], hash.as_str());
    // Another note's version is not one of this note; a moved note is gone.
    let other = restore(first, "alpha", &hash, &token).await;
    assert_eq!(other.status, StatusCode::NOT_FOUND, "{}", other.text);
    let gone = restore(first, "nope", &hash, &token).await;
    assert_eq!(gone.json()["reason"], "gone", "{}", gone.text);
    assert_eq!(read(root, "a/beta.md"), "# Beta\n\nv2\n");

    let restored = restore(first, "beta", &hash, &token).await;
    assert_eq!(restored.status, StatusCode::OK, "{}", restored.text);
    assert_eq!(restored.json()["id"], "beta");
    assert_eq!(restored.json()["contentHash"], sha256("# Beta\n"));
    assert_eq!(read(root, "a/beta.md"), "# Beta\n");
    let latest = get(app, "/api/agent/versions?id=beta&limit=1", &token).await;
    let latest = &latest.json()["versions"][0];
    assert_eq!(latest["id"], restored.json()["version"]);
    assert_eq!(latest["via"], "agent write agent");
    assert_eq!(latest["label"], format!("restored {first}"));
    // MCP answers as REST does.
    let v2 = sha256("# Beta\n\nv2\n");
    let second = get(app, "/api/agent/versions?id=beta", &token).await.json()["versions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["hash"] == v2.as_str())
        .unwrap()["id"]
        .clone();
    let arguments =
        json!({ "id": "beta", "version": second, "expected_content_hash": sha256("# Beta\n") });
    let answer = mcp_tool(app, &token, "restore_version", arguments).await;
    assert_eq!(
        (answer["id"].as_str(), answer["contentHash"].as_str()),
        (Some("beta"), Some(v2.as_str()))
    );
    assert!(answer["version"].is_i64(), "{answer}");
}

// --- Agent API 2 (PRD-052 § 1, card agents-2-api-gaps) ----------------------------------------

#[tokio::test]
async fn a_stale_hash_is_a_conflict_and_a_moved_note_is_gone() {
    let fixture = solo();
    let (app, root) = (&fixture.app, &fixture.root);
    let cookie = session(app).await;
    let token = token(app, &cookie, "a", "write").await;

    let note = get(app, "/api/agent/notes/beta", &token).await.json();
    let first = note["contentHash"].as_str().unwrap().to_string();
    assert_eq!(first, sha256("# Beta\n"));
    let put = |content: &str, hash: &str| {
        send(
            app,
            Method::PUT,
            "/api/agent/notes/beta",
            json!({ "content": content, "expectedContentHash": hash }),
            &token,
        )
    };
    let saved = put("# Beta\n\nv2\n", &first).await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    let second = saved.json()["contentHash"].as_str().unwrap().to_string();
    assert_eq!(second, sha256("# Beta\n\nv2\n"));

    // The hash read before that save is stale now: refused, the file kept as it is.
    let stale = put("# Beta\n\nlost\n", &first).await;
    assert_eq!(stale.status, StatusCode::CONFLICT, "{}", stale.text);
    assert_eq!(stale.json()["reason"], "conflict");
    assert_eq!(stale.json()["contentHash"], second.as_str());
    assert_eq!(read(root, "a/beta.md"), "# Beta\n\nv2\n");
    let bad = put("x", "not-a-hash").await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);

    // MCP names the current hash in its error.
    let error = mcp(&root.join("a"), Role::Write)
        .call(
            "write_note",
            json!({ "id": "beta", "content": "lost", "expected_content_hash": first }),
        )
        .await
        .unwrap_err();
    assert!(error.contains(&second), "{error}");

    // Moved: a write with a hash never recreates the old note.
    let moved = send(
        app,
        Method::POST,
        "/api/agent/notes/beta/move",
        json!({ "to": "archive/beta" }),
        &token,
    )
    .await;
    assert_eq!(moved.status, StatusCode::OK, "{}", moved.text);
    let gone = put("# Beta\n\nlost\n", &second).await;
    assert_eq!(gone.status, StatusCode::CONFLICT, "{}", gone.text);
    assert_eq!(gone.json()["reason"], "gone");
    assert!(!root.join("a/beta.md").exists());
    // Without a hash a write still creates (R6 behaviour).
    let plain = send(
        app,
        Method::PUT,
        "/api/agent/notes/beta",
        json!({ "content": "# Again\n" }),
        &token,
    )
    .await;
    assert_eq!(plain.status, StatusCode::OK);
    assert_eq!(read(root, "a/beta.md"), "# Again\n");
}

#[tokio::test]
async fn create_note_never_overwrites_and_renders_templates() {
    let dir = vault();
    let root = dir.path();
    write(
        root,
        "templates/card.md",
        "---\nstatus: backlog # new cards\ncreated: {{date:YYYY}}\nfoam_template:\n  name: Card\n---\n# {{title}}\n\n$FOAM_SLUG\n",
    );
    let mcp = mcp(root, Role::Write);

    let taken = mcp
        .call("create_note", json!({ "id": "alpha", "content": "pwned" }))
        .await
        .unwrap_err();
    assert!(taken.contains("already exists"), "{taken}");
    assert_eq!(read(root, "alpha.md"), "# Alpha\n\nLink to [[beta]].\n");

    let created = mcp
        .call(
            "create_note",
            json!({ "id": "notes/plain", "content": "Body\n", "frontmatter": { "status": "ready" } }),
        )
        .await
        .unwrap();
    let raw = read(root, "notes/plain.md");
    assert_eq!(raw, "---\nstatus: ready\n---\nBody\n");
    assert_eq!(created["contentHash"], sha256(&raw));

    mcp.call(
        "create_note",
        json!({ "id": "board/My Card", "template": "card" }),
    )
    .await
    .unwrap();
    let year = fluffmind_server::templates::Moment::now().year;
    assert_eq!(
        read(root, "board/My Card.md"),
        format!("---\nstatus: backlog # new cards\ncreated: {year}\n---\n# My Card\n\nmy-card\n")
    );

    for template in ["/etc/passwd", "../alpha.md", "a/../../b", "a\\b", ""] {
        let error = mcp
            .call("create_note", json!({ "id": "t", "template": template }))
            .await
            .unwrap_err();
        assert!(error.contains("templates folder"), "{template}: {error}");
    }
    let missing = mcp
        .call("create_note", json!({ "id": "t", "template": "nope.md" }))
        .await
        .unwrap_err();
    assert!(missing.contains("Template not found"), "{missing}");
    let both = mcp
        .call(
            "create_note",
            json!({ "id": "t", "template": "card.md", "content": "x" }),
        )
        .await
        .unwrap_err();
    assert!(both.contains("excludes"), "{both}");
    assert!(!root.join("t.md").exists());

    // A long title repeated: the note would be past what the index reads back.
    write(root, "templates/big.md", &"{{title}}".repeat(100_000));
    let long = "x".repeat(200);
    let error = mcp
        .call("create_note", json!({ "id": long, "template": "big" }))
        .await
        .unwrap_err();
    assert!(error.contains("over the"), "{error}");
    assert!(!root.join(format!("{long}.md")).exists());
}

#[tokio::test]
async fn a_rendered_template_over_the_note_cap_is_a_413_too_large() {
    let fixture = solo();
    let app = &fixture.app;
    let cookie = session(app).await;
    let token = token(app, &cookie, "a", "write").await;
    write(
        &fixture.root,
        "a/templates/big.md",
        &"{{title}}".repeat(100_000),
    );
    let long = "x".repeat(200);
    let answer = send(
        app,
        Method::POST,
        "/api/agent/notes",
        json!({ "id": long, "template": "big.md" }),
        &token,
    )
    .await;
    assert_eq!(
        answer.status,
        StatusCode::PAYLOAD_TOO_LARGE,
        "{}",
        answer.text
    );
    assert_eq!(answer.json()["reason"], "too-large");
}

#[tokio::test]
async fn a_create_on_an_existing_id_is_a_409_exists_over_rest() {
    let fixture = solo();
    let app = &fixture.app;
    let cookie = session(app).await;
    let token = token(app, &cookie, "a", "write").await;
    let taken = send(
        app,
        Method::POST,
        "/api/agent/notes",
        json!({ "id": "beta", "content": "pwned" }),
        &token,
    )
    .await;
    assert_eq!(taken.status, StatusCode::CONFLICT);
    assert_eq!(taken.json()["reason"], "exists");
    assert_eq!(read(&fixture.root, "a/beta.md"), "# Beta\n");
    let created = send(
        app,
        Method::POST,
        "/api/agent/notes",
        json!({ "id": "gamma", "content": "# Gamma\n" }),
        &token,
    )
    .await;
    assert_eq!(
        created.json(),
        json!({ "id": "gamma", "contentHash": sha256("# Gamma\n") })
    );
}

#[tokio::test]
async fn a_frontmatter_patch_keeps_every_other_byte() {
    let dir = vault();
    let root = dir.path();
    let card = "---\ntitle: Card # shown\nstatus: ready   # moved by agents\ntags: [a, b]\nowner: ann\n---\n\nBody with  odd   spacing\r\n[[beta]]\n";
    write(root, "card.md", card);
    let mcp = mcp(root, Role::Write);
    let patch = |args: Value| mcp.call("patch_frontmatter", args);

    let answer = patch(json!({
        "id": "card",
        "set": { "status": "in-review", "pr": 12 },
        "unset": ["owner"],
        "expected_content_hash": sha256(card),
    }))
    .await
    .unwrap();
    let patched = read(root, "card.md");
    assert_eq!(
        patched,
        "---\ntitle: Card # shown\nstatus: in-review   # moved by agents\ntags: [a, b]\npr: 12\n---\n\nBody with  odd   spacing\r\n[[beta]]\n"
    );
    assert_eq!(answer["contentHash"], sha256(&patched));

    // The old hash is stale: nothing written.
    let stale = patch(
        json!({ "id": "card", "set": { "status": "x" }, "expected_content_hash": sha256(card) }),
    )
    .await
    .unwrap_err();
    assert!(stale.contains("changed since"), "{stale}");
    assert_eq!(read(root, "card.md"), patched);

    // A patch that would not read back (an alias of the changed anchor): refused.
    let aliased = "---\na: &x 1\nb: *x\n---\nBody\n";
    write(root, "aliased.md", aliased);
    let error = patch(
        json!({ "id": "aliased", "set": { "a": 2 }, "expected_content_hash": sha256(aliased) }),
    )
    .await
    .unwrap_err();
    assert!(error.contains("cannot be patched in place"), "{error}");
    assert_eq!(read(root, "aliased.md"), aliased);

    for (key, value) in [("set", json!({})), ("unset", json!([]))] {
        let mut args = json!({ "id": "card", "expected_content_hash": sha256(&patched) });
        args[key] = value;
        assert!(patch(args).await.is_err(), "nothing to patch");
    }
    let both = patch(json!({ "id": "card", "set": { "a": 1 }, "unset": ["a"], "expected_content_hash": sha256(&patched) }))
        .await
        .unwrap_err();
    assert!(both.contains("both"), "{both}");
}

/// The cases `save_note` would write anew (its fallback drops comments and styles): the strict
/// path answers `400 frontmatter-style` and leaves the file as it was.
#[tokio::test]
async fn a_frontmatter_the_patch_cannot_keep_is_a_400_frontmatter_style() {
    let fixture = solo();
    let (app, root) = (&fixture.app, &fixture.root);
    let cookie = session(app).await;
    let token = token(app, &cookie, "a", "write").await;
    for (id, raw) in [
        (
            "flow",
            "---\n{status: draft, owner: ann} # one line\n---\nBody\n",
        ),
        ("json", "---json\n{ \"status\": \"draft\" }\n---\nBody\n"),
        (
            "indented",
            "---\n  status: draft\n  owner: ann\n---\nBody\n",
        ),
        ("none", "# No frontmatter\n"),
    ] {
        write(root, &format!("a/{id}.md"), raw);
        let answer = send(
            app,
            Method::PATCH,
            &format!("/api/agent/notes/{id}/frontmatter"),
            json!({ "set": { "status": "ready" }, "expectedContentHash": sha256(raw) }),
            &token,
        )
        .await;
        assert_eq!(
            answer.status,
            StatusCode::BAD_REQUEST,
            "{id}: {}",
            answer.text
        );
        assert_eq!(answer.json()["reason"], "frontmatter-style", "{id}");
        assert_eq!(read(root, &format!("a/{id}.md")), raw, "{id}");
    }
    let stale = send(
        app,
        Method::PATCH,
        "/api/agent/notes/beta/frontmatter",
        json!({ "set": { "a": 1 }, "expectedContentHash": sha256("old") }),
        &token,
    )
    .await;
    assert_eq!(stale.status, StatusCode::CONFLICT);
    assert_eq!(stale.json()["contentHash"], sha256("# Beta\n"));
    let no_hash = send(
        app,
        Method::PATCH,
        "/api/agent/notes/beta/frontmatter",
        json!({ "set": { "a": 1 } }),
        &token,
    )
    .await;
    assert_eq!(no_hash.status, StatusCode::BAD_REQUEST);
    let missing = send(
        app,
        Method::PATCH,
        "/api/agent/notes/nope/frontmatter",
        json!({ "set": { "a": 1 }, "expectedContentHash": sha256("x") }),
        &token,
    )
    .await;
    assert_eq!(missing.json()["reason"], "gone");
    assert!(!root.join("a/nope.md").exists());
    let not_a_route = send(
        app,
        Method::PATCH,
        "/api/agent/notes/beta",
        json!({}),
        &token,
    )
    .await;
    assert_eq!(not_a_route.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn query_notes_lists_matching_cards_inside_the_content_roots() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "foam/board/a.md",
        "---\nstatus: ready\npriority: P1\n---\n# Card A\n",
    );
    write(
        root,
        "foam/board/b.md",
        "---\nstatus: backlog\n---\n# Card B\n",
    );
    write(
        root,
        "foam/board/c.md",
        "---\nstatus: [ready, blocked]\n---\n# Card C\n",
    );
    write(
        root,
        "foam/board/d.md",
        "---js\n{ status: 'ready' }\n---\n# Evil\n",
    );
    write(
        root,
        "foam/other/e.md",
        "---\nstatus: ready\n---\n# Elsewhere\n",
    );
    write(
        root,
        "outside/board/f.md",
        "---\nstatus: ready\n---\n# Outside\n",
    );
    let mut entry = entry("default", root);
    entry.content_roots = vec!["foam".into()];
    let mcp = mcp_with(entry, Role::Read);

    let ready = mcp
        .call(
            "query_notes",
            json!({ "folder": "foam/board", "where": "status=ready", "keys": ["priority", "nope"] }),
        )
        .await
        .unwrap();
    assert_eq!(
        ready,
        json!({
            "notes": [
                { "id": "foam/board/a", "title": "Card A", "contentHash": sha256("---\nstatus: ready\npriority: P1\n---\n# Card A\n"), "frontmatter": { "priority": "P1" } },
                { "id": "foam/board/c", "title": "Card C", "contentHash": sha256("---\nstatus: [ready, blocked]\n---\n# Card C\n"), "frontmatter": {} },
            ],
            "truncated": false,
        })
    );
    // The whole vault: never a note outside the content roots, never the `---js` one.
    let all = mcp
        .call("query_notes", json!({ "where": "status=ready" }))
        .await
        .unwrap();
    let ids: Vec<&str> = all["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["foam/board/a", "foam/board/c", "foam/other/e"]);
    let first = mcp
        .call(
            "query_notes",
            json!({ "folder": "foam/board/", "limit": 1 }),
        )
        .await
        .unwrap();
    assert_eq!(first["notes"].as_array().unwrap().len(), 1);
    assert_eq!(first["truncated"], true);
    for args in [
        json!({ "folder": "../x" }),
        json!({ "folder": "/etc" }),
        json!({ "where": "status" }),
        json!({ "limit": 0 }),
        json!({ "keys": "a,b" }),
    ] {
        assert!(
            mcp.call("query_notes", args.clone()).await.is_err(),
            "{args}"
        );
    }
    let outside = mcp
        .call("query_notes", json!({ "folder": "outside" }))
        .await
        .unwrap();
    assert_eq!(outside["notes"], json!([]));
}

#[tokio::test]
async fn query_notes_over_rest_takes_its_query_string() {
    let fixture = solo();
    let app = &fixture.app;
    let cookie = session(app).await;
    let token = token(app, &cookie, "a", "read").await;
    write(
        &fixture.root,
        "a/board/x.md",
        "---\nstatus: ready\nowner: ann\n---\n# X\n",
    );
    let answer = get(
        app,
        "/api/agent/notes?folder=board&where=status%3Dready&keys=owner,status&limit=5",
        &token,
    )
    .await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    assert_eq!(answer.json()["notes"][0]["id"], "board/x");
    assert_eq!(
        answer.json()["notes"][0]["frontmatter"],
        json!({ "owner": "ann", "status": "ready" })
    );
    for uri in [
        "/api/agent/notes?folder=../a",
        "/api/agent/notes?limit=0",
        "/api/agent/notes?limit=1001",
        "/api/agent/notes?limit=ten",
    ] {
        let bad = get(app, uri, &token).await;
        assert_eq!(bad.status, StatusCode::BAD_REQUEST, "{uri}");
    }
}

#[tokio::test]
async fn move_note_rewrites_links_and_refuses_a_taken_id() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "index.md", "# Index\n\nSee [[notes/beta]].\n");
    write(root, "notes/beta.md", "# Beta\n");
    write(root, "taken.md", "# Taken\n");
    let mcp = mcp(root, Role::Write);

    let taken = mcp
        .call("move_note", json!({ "id": "notes/beta", "to": "taken" }))
        .await
        .unwrap_err();
    assert!(taken.contains("already there"), "{taken}");
    assert_eq!(read(root, "taken.md"), "# Taken\n");

    let moved = mcp
        .call(
            "move_note",
            json!({ "id": "notes/beta", "to": "archive/beta" }),
        )
        .await
        .unwrap();
    assert_eq!(moved["id"], "archive/beta");
    assert_eq!(moved["links"]["links"], 1, "{moved}");
    assert_eq!(read(root, "index.md"), "# Index\n\nSee [[archive/beta]].\n");
    assert!(!root.join("notes/beta.md").exists());
}

#[tokio::test]
async fn a_move_over_rest_answers_409_exists_on_a_taken_id() {
    let fixture = solo();
    let app = &fixture.app;
    let cookie = session(app).await;
    let token = token(app, &cookie, "a", "write").await;
    let taken = send(
        app,
        Method::POST,
        "/api/agent/notes/beta/move",
        json!({ "to": "alpha" }),
        &token,
    )
    .await;
    assert_eq!(taken.status, StatusCode::CONFLICT);
    assert_eq!(taken.json()["reason"], "exists");
    let not_a_route = send(
        app,
        Method::POST,
        "/api/agent/notes/beta",
        json!({}),
        &token,
    )
    .await;
    assert_eq!(not_a_route.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_token_for_vault_a_cannot_read_vault_b() {
    let fixture = solo();
    let app = &fixture.app;
    let cookie = session(app).await;
    let token_a = token(app, &cookie, "a", "write").await;

    let only_b = get(app, "/api/agent/notes/only-b", &token_a).await;
    assert_eq!(only_b.status, StatusCode::NOT_FOUND);
    let hits = get(app, "/api/agent/notes/search?q=only", &token_a).await;
    assert_eq!(hits.json(), json!([]));
    let graph = get(app, "/api/agent/graph", &token_a).await.json();
    assert!(!graph.to_string().contains("only-b"));
    let answer = mcp_call(
        app,
        &token_a,
        "tools/call",
        json!({ "name": "read_note", "arguments": { "id": "only-b" } }),
    )
    .await;
    assert_eq!(answer.json()["result"]["isError"], true, "{}", answer.text);
    // The token opens no other route: not the vault APIs, not the token management.
    for uri in [
        "/core/v1/vaults/b/notes",
        "/core/v1/vaults/b/notes/only-b",
        "/api/notes",
        "/api/vaults/b/agent",
        "/api/vaults/a/agent",
    ] {
        let answer = get(app, uri, &token_a).await;
        assert_eq!(answer.status, StatusCode::UNAUTHORIZED, "{uri}");
        assert!(!answer.text.contains("Only in b"), "{uri}");
    }
    // A session is no agent token either.
    let with_session = get(app, "/api/agent/workspace", &cookie).await;
    assert_eq!(with_session.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn revoking_or_turning_access_off_stops_a_token() {
    let fixture = solo();
    let app = &fixture.app;
    let cookie = session(app).await;
    let token = token(app, &cookie, "a", "read").await;
    let listed = get(app, "/api/vaults/a/agent", &cookie).await.json();
    assert_eq!(listed["agentEnabled"], true);
    let row = &listed["tokens"][0];
    assert_eq!(row["scope"], "read");
    assert_eq!(row["tokenPrefix"], token[9..17]);
    assert!(row.get("hash").is_none() && !listed.to_string().contains(&token));

    let off = send(
        app,
        Method::PATCH,
        "/api/vaults/a/agent",
        json!({ "agentEnabled": false }),
        &cookie,
    )
    .await;
    assert_eq!(off.status, StatusCode::OK);
    let refused = get(app, "/api/agent/workspace", &token).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN, "{}", refused.text);
    let create = send(
        app,
        Method::POST,
        "/api/vaults/a/agent/tokens",
        json!({ "name": "n", "scope": "read" }),
        &cookie,
    )
    .await;
    assert_eq!(create.status, StatusCode::BAD_REQUEST, "no token while off");
    send(
        app,
        Method::PATCH,
        "/api/vaults/a/agent",
        json!({ "agentEnabled": true }),
        &cookie,
    )
    .await;
    assert_eq!(
        get(app, "/api/agent/workspace", &token).await.status,
        StatusCode::OK
    );

    let id = row["id"].as_str().unwrap();
    let wrong_vault = send(
        app,
        Method::DELETE,
        &format!("/api/vaults/b/agent/tokens/{id}"),
        json!({}),
        &cookie,
    )
    .await;
    assert_eq!(wrong_vault.status, StatusCode::NOT_FOUND);
    let revoked = send(
        app,
        Method::DELETE,
        &format!("/api/vaults/a/agent/tokens/{id}"),
        json!({}),
        &cookie,
    )
    .await;
    assert_eq!(revoked.json(), json!({ "ok": true }));
    assert_eq!(
        get(app, "/api/agent/workspace", &token).await.status,
        StatusCode::UNAUTHORIZED
    );
    let listed = get(app, "/api/vaults/a/agent", &cookie).await.json();
    assert!(listed["tokens"][0]["revokedAt"].is_string());
}

#[tokio::test]
async fn forged_tokens_lock_the_client_out() {
    let fixture = solo();
    let app = &fixture.app;
    let cookie = session(app).await;
    let token = token(app, &cookie, "a", "read").await;
    let from = |auth: &str, peer: u8| {
        request(&Method::GET, "/api/agent/workspace", None, Some(auth), peer)
    };
    for _ in 0..5 {
        let forged = call(app, from("fm_agent_00000000_forged", 7)).await;
        assert_eq!(forged.status, StatusCode::UNAUTHORIZED);
    }
    // Even the right token waits now, from that client only.
    assert_eq!(
        call(app, from(&token, 7)).await.status,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(call(app, from(&token, 8)).await.status, StatusCode::OK);
    // A missing token is not a guess.
    for _ in 0..6 {
        let none = call(
            app,
            request(&Method::GET, "/api/agent/workspace", None, None, 9),
        )
        .await;
        assert_eq!(none.status, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(call(app, from(&token, 9)).await.status, StatusCode::OK);
}

#[tokio::test]
async fn mcp_over_http_lists_the_tools_and_calls_them() {
    let fixture = solo();
    let app = &fixture.app;
    let cookie = session(app).await;
    let token = token(app, &cookie, "a", "write").await;

    let init = mcp_call(
        app,
        &token,
        "initialize",
        json!({
            "protocolVersion": "2025-03-26",
            "capabilities": {},
            "clientInfo": { "name": "test", "version": "1" },
        }),
    )
    .await;
    assert_eq!(init.status, StatusCode::OK, "{}", init.text);
    assert_eq!(init.json()["result"]["serverInfo"]["name"], "fluffmind");

    let list = mcp_call(app, &token, "tools/list", json!({})).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    // Settings → Agents shows the endpoint with `?vault=<id>` (UI-9): the query is ignored,
    // the token names the vault.
    let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} });
    let with_query = send(app, Method::POST, "/api/mcp?vault=a", body, &token).await;
    assert_eq!(with_query.status, StatusCode::OK, "{}", with_query.text);
    assert_eq!(with_query.json()["result"], list.json()["result"]);
    let listed = list.json()["result"]["tools"].clone();
    let names: Vec<&str> = listed
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "get_workspace",
            "search_notes",
            "read_note",
            "write_note",
            "create_note",
            "patch_frontmatter",
            "query_notes",
            "move_note",
            "list_versions",
            "restore_version",
            "list_backlinks",
            "get_graph",
            "create_task"
        ]
    );
    // The schemas of Node's zod definitions.
    let schema = |name: &str| {
        listed
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == name)
            .unwrap()["inputSchema"]
            .clone()
    };
    assert_eq!(schema("search_notes")["required"], json!(["query"]));
    assert_eq!(
        schema("search_notes")["properties"]["limit"]["maximum"],
        100
    );
    assert_eq!(schema("write_note")["required"], json!(["id", "content"]));
    assert_eq!(schema("create_task")["required"], json!(["text"]));
    assert!(schema("create_task")["properties"]["note_id"].is_object());
    assert_eq!(
        schema("patch_frontmatter")["required"],
        json!(["id", "expected_content_hash"])
    );
    assert_eq!(schema("move_note")["required"], json!(["id", "to"]));
    assert_eq!(listed.as_array().unwrap().len(), tools().len());

    let found = mcp_call(
        app,
        &token,
        "tools/call",
        json!({ "name": "search_notes", "arguments": { "query": "beta" } }),
    )
    .await;
    let result = &found.json()["result"];
    assert_eq!(result["isError"], false, "{}", found.text);
    let text = result["content"][0]["text"].as_str().unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(text).unwrap(),
        json!([{ "id": "beta", "title": "Beta" }])
    );
    let unknown = mcp_call(
        app,
        &token,
        "tools/call",
        json!({ "name": "rm_rf", "arguments": {} }),
    )
    .await;
    assert!(unknown.json()["error"].is_object(), "{}", unknown.text);

    // Answers are bounded.
    let big = format!("# Big\n\n{}\n", "x".repeat(MAX_OUTPUT));
    write(&fixture.root, "a/big.md", &big);
    let read = mcp_call(
        app,
        &token,
        "tools/call",
        json!({ "name": "read_note", "arguments": { "id": "big" } }),
    )
    .await;
    let result = &read.json()["result"];
    assert_eq!(result["isError"], true);
    assert!(result["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("limit"));
    // The REST API too.
    let rest = get(app, "/api/agent/notes/big", &token).await;
    assert_eq!(
        rest.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        rest.text
    );
    assert!(rest.json()["error"].as_str().unwrap().contains("limit"));
    assert_eq!(
        get(app, "/api/agent/notes/beta", &token).await.status,
        StatusCode::OK
    );

    // Without a token: refused before MCP.
    let anonymous = call(
        app,
        request(
            &Method::POST,
            "/api/mcp",
            Some(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })),
            None,
            1,
        ),
    )
    .await;
    assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);
}

// --- `fluffmind token` ------------------------------------------------------------------------

/// Runs the binary on `data`; returns (success, stdout, stderr).
fn fluffmind(data: &Path, args: &[&str]) -> (bool, String, String) {
    let home = tempfile::tempdir().unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_fluffmind"))
        .args(args)
        .arg("--data-dir")
        .arg(data)
        .env_clear()
        .env("HOME", home.path())
        .output()
        .unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    (
        output.status.success(),
        text(output.stdout),
        text(output.stderr),
    )
}

#[tokio::test]
async fn the_owner_creates_lists_and_revokes_tokens_from_the_command_line() {
    let root = tempfile::tempdir().unwrap();
    let (vault, data) = (root.path().join("vault"), root.path().join("data"));
    write(&vault, "alpha.md", "# Alpha\n");
    // `serve --vault <folder>`: the vault is `default`.
    let (ok, _, error) = fluffmind(
        &data,
        &["token", "create", "--vault", "nope", "--scope", "read"],
    );
    assert!(!ok && error.contains("Unknown vault"), "{error}");
    let (ok, stdout, error) = fluffmind(
        &data,
        &[
            "token", "create", "--vault", "default", "--scope", "read", "--name", "laptop",
        ],
    );
    assert!(ok, "{error}");
    let token = stdout.trim().to_string();
    assert!(
        token.starts_with("fm_agent_") && !error.contains(&token),
        "{stdout}"
    );

    let app = router(Config {
        vaults: vec![entry("default", &vault)],
        data_dir: Some(data.clone()),
        ..Default::default()
    })
    .unwrap();
    let workspace = get(&app, "/api/agent/workspace", &token).await;
    assert_eq!(workspace.status, StatusCode::OK, "{}", workspace.text);
    assert_eq!(workspace.json()["scope"], "read");

    let (ok, listed, _) = fluffmind(&data, &["token", "list"]);
    assert!(
        ok && listed.contains("default\tread\t") && listed.contains("laptop"),
        "{listed}"
    );
    assert!(!listed.contains(&token), "never the secret");
    let id = listed.split('\t').next().unwrap();
    let (ok, other, _) = fluffmind(&data, &["token", "list", "--vault", "other"]);
    assert!(ok && other.is_empty());
    let (ok, _, error) = fluffmind(&data, &["token", "revoke", "nope"]);
    assert!(!ok && error.contains("No agent token"), "{error}");
    assert!(fluffmind(&data, &["token", "revoke", id]).0);
    assert_eq!(
        get(&app, "/api/agent/workspace", &token).await.status,
        StatusCode::UNAUTHORIZED
    );
    let (_, listed, _) = fluffmind(&data, &["token", "list"]);
    assert!(listed.contains("revoked "), "{listed}");
}

#[test]
fn in_team_mode_a_command_line_token_acts_for_a_vault_owner() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    write(root.path(), "vaults/handbook/welcome.md", "# Welcome\n");
    std::fs::create_dir_all(&data).unwrap();
    let toml = "[auth]\nmode = \"users\"\n\n[[vaults]]\nid = \"handbook\"\npath = \"../vaults/handbook\"\n";
    std::fs::write(data.join("fluffmind.toml"), toml).unwrap();
    bootstrap_admin(&data, Some("admin@example.org"), Some(PASSWORD)).unwrap();
    let store = Store::open(&data).unwrap();
    let reader = store
        .create_user("reader@example.org", "reader", None, false)
        .unwrap();
    store
        .set_grant("handbook", Subject::User(reader), Role::Read)
        .unwrap();
    let create = |extra: &[&str]| {
        let mut args = vec!["token", "create", "--vault", "handbook", "--scope", "write"];
        args.extend_from_slice(extra);
        fluffmind(&data, &args)
    };
    let (ok, _, error) = create(&[]);
    assert!(!ok && error.contains("--user"), "{error}");
    let (ok, _, error) = create(&["--user", "reader@example.org"]);
    assert!(!ok && error.contains("does not own"), "{error}");
    let (ok, _, error) = create(&["--user", "ghost@example.org"]);
    assert!(!ok && error.contains("No active account"), "{error}");
    let (ok, stdout, error) = create(&["--user", "admin@example.org"]);
    assert!(ok && stdout.trim().starts_with("fm_agent_"), "{error}");
}

// --- Team mode: a token is never broader than its issuer --------------------------------------

#[tokio::test]
async fn a_team_token_follows_its_issuers_role() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    write(root.path(), "vaults/handbook/welcome.md", "# Welcome\n");
    std::fs::create_dir_all(&data).unwrap();
    let toml = "[auth]\nmode = \"users\"\n\n[[vaults]]\nid = \"handbook\"\npath = \"../vaults/handbook\"\n";
    std::fs::write(data.join("fluffmind.toml"), toml).unwrap();
    bootstrap_admin(&data, Some("admin@example.org"), Some(PASSWORD)).unwrap();
    let store = Store::open(&data).unwrap();
    let hash = hash_secret(PASSWORD).unwrap();
    let owner = store
        .create_user("owner@example.org", "owner", Some(&hash), false)
        .unwrap();
    let grant = |role| {
        store
            .set_grant("handbook", Subject::User(owner), role)
            .unwrap()
    };
    grant(Role::Owner);
    let app = router(Config {
        vaults: load_entries(&data).unwrap(),
        users: true,
        data_dir: Some(data.clone()),
        token: Some("core-token".into()),
        ..Default::default()
    })
    .unwrap();
    let cookie = sign_in(
        &app,
        json!({ "email": "owner@example.org", "password": PASSWORD }),
    )
    .await;
    let token = token(&app, &cookie, "handbook", "write").await;
    let put = |content: &'static str| {
        let app = app.clone();
        let token = token.clone();
        async move {
            send(
                &app,
                Method::PUT,
                "/api/agent/notes/welcome",
                json!({ "content": content }),
                &token,
            )
            .await
            .status
        }
    };
    assert_eq!(put("# By the agent\n").await, StatusCode::OK);

    // The issuer drops to read: the token reads, no longer writes.
    grant(Role::Read);
    assert_eq!(put("# Again\n").await, StatusCode::FORBIDDEN);
    let hash = sha256("# By the agent\n");
    for (method, uri, body) in [
        (
            Method::POST,
            "/api/agent/notes",
            json!({ "id": "new", "content": "x" }),
        ),
        (
            Method::PATCH,
            "/api/agent/notes/welcome/frontmatter",
            json!({ "set": { "a": 1 }, "expectedContentHash": hash }),
        ),
        (
            Method::POST,
            "/api/agent/notes/welcome/move",
            json!({ "to": "moved" }),
        ),
    ] {
        let answer = send(&app, method.clone(), uri, body, &token).await;
        assert_eq!(answer.status, StatusCode::FORBIDDEN, "{method} {uri}");
    }
    assert!(!root.path().join("vaults/handbook/new.md").exists());
    assert!(!root.path().join("vaults/handbook/moved.md").exists());
    let workspace = get(&app, "/api/agent/workspace", &token).await;
    assert_eq!(workspace.json()["scope"], "read");
    // No grant at all, or a disabled account: nothing.
    store
        .set_grant("handbook", Subject::User(owner), Role::Owner)
        .unwrap();
    assert_eq!(put("# Back\n").await, StatusCode::OK);
    store.update_user(owner, None, None, Some(true)).unwrap();
    assert_eq!(
        get(&app, "/api/agent/workspace", &token).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        std::fs::read_to_string(root.path().join("vaults/handbook/welcome.md")).unwrap(),
        "# Back\n"
    );

    // The core's bearer is nobody: it cannot issue a token in team mode.
    let by_core = send(
        &app,
        Method::POST,
        "/api/vaults/handbook/agent/tokens",
        json!({ "name": "core", "scope": "read" }),
        "core-token",
    )
    .await;
    assert_eq!(by_core.status, StatusCode::FORBIDDEN, "{}", by_core.text);
    // A token from a solo instance (no issuer) opens nothing in team mode.
    let (_, solo) = store
        .create_agent_token("handbook", "solo", Role::Write, None)
        .unwrap();
    assert_eq!(
        get(&app, "/api/agent/workspace", &solo).await.status,
        StatusCode::UNAUTHORIZED
    );
}
