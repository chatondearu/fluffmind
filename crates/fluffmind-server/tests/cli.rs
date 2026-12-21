//! The agent CLI (card A3, ADR-034 § 2, 3, 8): `fluffmind note …` and `fluffmind agent …` run as
//! the binary against an in-process server on a loopback port (the old `packages/cli`
//! `core.test.ts` cases, ported), and its guards against fake servers that log every request.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};

use axum::extract::Request;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use fluffmind_server::agent;
use fluffmind_server::config::VaultEntry;
use fluffmind_server::server::{router, Config};
use fluffmind_server::team::Role;
use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;

fn write(root: &Path, rel: &str, content: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

async fn serve(app: Router) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let service = app.into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, service).await });
    origin
}

/// An open instance serving vault `default`, with a write and a read agent token.
struct Instance {
    dir: tempfile::TempDir,
    origin: String,
    write_token: String,
    read_token: String,
}

impl Instance {
    fn vault(&self) -> PathBuf {
        self.dir.path().join("vault")
    }
}

async fn instance() -> Instance {
    let (instance, app) = instance_app("");
    Instance {
        origin: serve(app).await,
        ..instance
    }
}

/// An instance and its app, not served yet (`origin` as given).
fn instance_app(origin: &str) -> (Instance, Router) {
    let dir = tempfile::tempdir().unwrap();
    let (vault, data) = (dir.path().join("vault"), dir.path().join("data"));
    write(
        &vault,
        "alpha.md",
        "# Alpha\n\nLink to [[projects/beta]].\n",
    );
    write(&vault, "projects/beta.md", "# Beta\n\nBacklink target.\n");
    write(
        &vault,
        "board/card.md",
        "---\nstatus: backlog\n---\n# Card\n",
    );
    write(&vault, "templates/card.md", "# {{title}}\n\nNew card.\n");
    std::fs::create_dir_all(&data).unwrap();
    let app = router(Config {
        vaults: vec![VaultEntry {
            id: "default".into(),
            path: vault,
            ..Default::default()
        }],
        data_dir: Some(data.clone()),
        // No session ends by itself during a test (versions would appear on their own).
        snapshot_idle: std::time::Duration::from_secs(300),
        ..Default::default()
    })
    .unwrap();
    let write_token = agent::issue(&data, "default", Role::Write, "cli", None).unwrap();
    let read_token = agent::issue(&data, "default", Role::Read, "reader", None).unwrap();
    let instance = Instance {
        origin: origin.into(),
        dir,
        write_token,
        read_token,
    };
    (instance, app)
}

/// Every request a fake server got: method, path and query, `Authorization`.
type Log = Arc<Mutex<Vec<(String, String, Option<String>)>>>;

/// A fake FluffMind: `/health` with `agent_api`, every other request logged and answered by
/// `answer`.
async fn fake(agent_api: u64, answer: fn(&str) -> Response) -> (String, Log) {
    let log: Log = Arc::default();
    let logged = log.clone();
    let app = Router::new()
        .route(
            "/health",
            get(move || async move {
                Json(json!({ "ok": true, "app": "fluffmind", "agentApi": agent_api }))
            }),
        )
        .fallback(move |request: Request| {
            let log = logged.clone();
            async move {
                let path = request.uri().to_string();
                let auth = request
                    .headers()
                    .get(header::AUTHORIZATION)
                    .map(|v| v.to_str().unwrap().to_string());
                log.lock()
                    .unwrap()
                    .push((request.method().to_string(), path.clone(), auth));
                answer(&path)
            }
        });
    (serve(app).await, log)
}

/// A workspace answer for vault `v`.
fn workspace(_: &str) -> Response {
    Json(json!({ "id": "v", "scope": "write" })).into_response()
}

fn requests(log: &Log) -> Vec<(String, String, Option<String>)> {
    log.lock().unwrap().clone()
}

struct Run {
    code: i32,
    out: Value,
    err: Value,
    stderr: String,
}

/// The binary with only `HOME` (its config dir: credentials.toml), `PATH` and `env`, run in
/// `home` (no `.fluffmind.toml` above it).
async fn cli(home: &Path, env: &[(&str, &str)], args: &[&str], stdin: &str) -> Run {
    cli_in(home, home, env, args, stdin).await
}

/// `cli`, run in `dir` (a repo with its mapping file).
async fn cli_in(dir: &Path, home: &Path, env: &[(&str, &str)], args: &[&str], stdin: &str) -> Run {
    let mut command = tokio::process::Command::new(env!("CARGO_BIN_EXE_fluffmind"));
    command
        .args(args)
        .current_dir(dir)
        .env_clear()
        .env("HOME", home)
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .envs(env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    // A command that exits before reading stdin (a refused id) closes the pipe: not a failure.
    if let Err(e) = input.write_all(stdin.as_bytes()).await {
        assert_eq!(e.kind(), std::io::ErrorKind::BrokenPipe, "{e}");
    }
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

/// One CLI user: a home, an environment and target flags added to every command.
struct Ctx<'a> {
    home: &'a Path,
    env: &'a [(&'a str, &'a str)],
    target: &'a [&'a str],
}

impl Ctx<'_> {
    async fn run(&self, args: &[&str], stdin: &str) -> Run {
        let all: Vec<&str> = args.iter().chain(self.target).copied().collect();
        cli(self.home, self.env, &all, stdin).await
    }
}

/// Runs every command on `instance` with `target` (flags) and `env`: the old `core.test.ts`
/// cases plus agent API 2's.
async fn every_command(instance: &Instance, home: &Path, env: &[(&str, &str)], target: &[&str]) {
    let vault = instance.vault();
    let ctx = Ctx { home, env, target };
    let ok = |run: &Run| assert_eq!(run.code, 0, "{}", run.stderr);

    let status = ctx.run(&["agent", "status"], "").await;
    ok(&status);
    assert_eq!(status.out["id"], "default");
    assert_eq!(status.out["scope"], "write");
    assert_eq!(status.out["origin"], instance.origin.as_str());

    let search = ctx.run(&["note", "search", "alp"], "").await;
    ok(&search);
    assert_eq!(search.out, json!([{ "id": "alpha", "title": "Alpha" }]));

    let read_beta = ctx.run(&["note", "read", "projects/beta"], "").await;
    ok(&read_beta);
    assert_eq!(read_beta.out["title"], "Beta");
    assert_eq!(read_beta.out["content"], "# Beta\n\nBacklink target.\n");

    // A write over the hash read.
    let hash = read_beta.out["contentHash"].as_str().unwrap();
    let written = ctx
        .run(
            &[
                "note",
                "write",
                "projects/beta",
                "--stdin",
                "--expect",
                hash,
            ],
            "# Beta\n\nEdited.\n",
        )
        .await;
    ok(&written);
    assert!(written.out["contentHash"].is_string());
    assert_eq!(read(&vault, "projects/beta.md"), "# Beta\n\nEdited.\n");

    // A create through `write --create`, from a file.
    let file = home.join("hello.md");
    std::fs::write(&file, "# Hello\n\n[[alpha]]\n").unwrap();
    let file = file.to_str().unwrap();
    let created = ctx
        .run(
            &[
                "note",
                "write",
                "notes/hello world",
                "--file",
                file,
                "--create",
            ],
            "",
        )
        .await;
    ok(&created);
    assert_eq!(created.out["id"], "notes/hello world");
    assert_eq!(
        read(&vault, "notes/hello world.md"),
        "# Hello\n\n[[alpha]]\n"
    );

    let from_stdin = ctx
        .run(&["note", "create", "inbox/idea", "--stdin"], "An idea\n")
        .await;
    ok(&from_stdin);
    assert_eq!(read(&vault, "inbox/idea.md"), "An idea\n");
    let from_template = ctx
        .run(&["note", "create", "board/new", "--template", "card"], "")
        .await;
    ok(&from_template);
    assert_eq!(read(&vault, "board/new.md"), "# new\n\nNew card.\n");
    let again = ctx
        .run(&["note", "create", "inbox/idea", "--stdin"], "Again\n")
        .await;
    assert_eq!((again.code, &again.err["reason"]), (1, &json!("exists")));

    // Frontmatter patch over the hash read, then a query that finds it.
    let card = ctx.run(&["note", "read", "board/card"], "").await;
    ok(&card);
    let hash = card.out["contentHash"].as_str().unwrap();
    let patched = ctx
        .run(
            &[
                "note",
                "patch",
                "board/card",
                "--set",
                "status=ready",
                "--set",
                "owner=me",
                "--expect",
                hash,
            ],
            "",
        )
        .await;
    ok(&patched);
    assert_eq!(
        read(&vault, "board/card.md"),
        "---\nstatus: ready\nowner: me\n---\n# Card\n"
    );
    let query = ctx
        .run(
            &[
                "note",
                "query",
                "--folder",
                "board",
                "--where",
                "status=ready",
                "--keys",
                "status,owner",
            ],
            "",
        )
        .await;
    ok(&query);
    assert_eq!(
        query.out["notes"],
        json!([{
            "id": "board/card",
            "title": "Card",
            "contentHash": patched.out["contentHash"],
            "frontmatter": { "status": "ready", "owner": "me" },
        }])
    );

    // A move rewrites the links to the note.
    let moved = ctx
        .run(&["note", "move", "projects/beta", "archive/beta"], "")
        .await;
    ok(&moved);
    assert_eq!(moved.out["id"], "archive/beta");
    assert!(read(&vault, "alpha.md").contains("[[archive/beta]]"));

    let missing = ctx.run(&["note", "read", "nope"], "").await;
    assert_eq!(missing.code, 1);
    assert_eq!(missing.err["error"], "Note not found: nope");
}

#[tokio::test(flavor = "multi_thread")]
async fn every_command_with_a_token_from_agent_login() {
    let instance = instance().await;
    let home = tempfile::tempdir().unwrap();
    let origin = instance.origin.as_str();
    let target = ["--server", origin, "--vault", "default"];
    let login = cli(
        home.path(),
        &[],
        &["agent", "login", "--server", origin, "--vault", "default"],
        &format!("{}\n", instance.write_token),
    )
    .await;
    assert_eq!(login.code, 0, "{}", login.stderr);
    assert_eq!(login.out["scope"], "write");
    let stored = PathBuf::from(login.out["stored"].as_str().unwrap());
    assert!(stored.starts_with(home.path()), "{}", stored.display());
    let text = std::fs::read_to_string(&stored).unwrap();
    assert!(text.contains(&instance.write_token) && text.contains(origin));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&stored), 0o600);
        assert_eq!(mode(stored.parent().unwrap()), 0o700);
    }

    every_command(&instance, home.path(), &[], &target).await;

    // Stored credentials are listed without their token.
    let listed = cli(home.path(), &[], &["agent", "status"], "").await;
    assert_eq!(listed.code, 0, "{}", listed.stderr);
    assert_eq!(
        listed.out["credentials"],
        json!([{ "origin": origin, "vault": "default" }])
    );
    assert!(!listed.out.to_string().contains("fm_agent_"));

    let logout = cli(
        home.path(),
        &[],
        &["agent", "logout", "--server", origin, "--vault", "default"],
        "",
    )
    .await;
    assert_eq!((logout.code, &logout.out["removed"]), (0, &json!(true)));
    assert!(!std::fs::read_to_string(&stored)
        .unwrap()
        .contains("fm_agent_"));
    let gone = cli(
        home.path(),
        &[],
        &[
            "note", "read", "alpha", "--server", origin, "--vault", "default",
        ],
        "",
    )
    .await;
    assert_eq!(gone.code, 2);
    assert!(gone.err["error"].as_str().unwrap().contains("agent login"));
}

#[tokio::test(flavor = "multi_thread")]
async fn every_command_with_a_token_from_the_environment() {
    let instance = instance().await;
    let home = tempfile::tempdir().unwrap();
    let env = [
        ("FLUFFMIND_URL", instance.origin.as_str()),
        ("FLUFFMIND_TOKEN", instance.write_token.as_str()),
    ];
    every_command(&instance, home.path(), &env, &[]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn scopes_and_bad_tokens_map_to_exit_codes() {
    let instance = instance().await;
    let home = tempfile::tempdir().unwrap();
    let as_reader = [
        ("FLUFFMIND_URL", instance.origin.as_str()),
        ("FLUFFMIND_TOKEN", instance.read_token.as_str()),
    ];
    let status = cli(home.path(), &as_reader, &["agent", "status"], "").await;
    assert_eq!((status.code, &status.out["scope"]), (0, &json!("read")));
    let refused = cli(
        home.path(),
        &as_reader,
        &["note", "write", "alpha", "--stdin", "--create"],
        "pwned",
    )
    .await;
    assert_eq!(
        refused.code, 2,
        "a read token cannot write: {}",
        refused.stderr
    );
    assert_eq!(
        read(&instance.vault(), "alpha.md"),
        "# Alpha\n\nLink to [[projects/beta]].\n"
    );
    let forged = [
        ("FLUFFMIND_URL", instance.origin.as_str()),
        ("FLUFFMIND_TOKEN", "fm_agent_00000000_forged"),
    ];
    let bad = cli(home.path(), &forged, &["note", "read", "alpha"], "").await;
    assert_eq!(bad.code, 2);
    assert_eq!(bad.err["error"], "Invalid or revoked agent token");
    // A login with a token the server refuses stores nothing.
    let login = cli(
        home.path(),
        &[],
        &[
            "agent",
            "login",
            "--server",
            &instance.origin,
            "--vault",
            "default",
        ],
        "fm_agent_00000000_forged\n",
    )
    .await;
    assert_eq!(login.code, 2);
    let listed = cli(home.path(), &[], &["agent", "status"], "").await;
    assert_eq!(listed.out["credentials"], json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_conflict_exits_1_with_the_current_hash() {
    let instance = instance().await;
    let home = tempfile::tempdir().unwrap();
    let env = [
        ("FLUFFMIND_URL", instance.origin.as_str()),
        ("FLUFFMIND_TOKEN", instance.write_token.as_str()),
    ];
    let stale = "0".repeat(64);
    let run = cli(
        home.path(),
        &env,
        &["note", "write", "alpha", "--stdin", "--expect", &stale],
        "lost update\n",
    )
    .await;
    assert_eq!(run.code, 1, "{}", run.stderr);
    assert_eq!(run.err["reason"], "conflict");
    let current = fluffmind_server::vault::content_hash(&read(&instance.vault(), "alpha.md"));
    assert_eq!(run.err["contentHash"], current.as_str());
    assert_eq!(
        read(&instance.vault(), "alpha.md"),
        "# Alpha\n\nLink to [[projects/beta]].\n"
    );
    // A patch too.
    let patch = cli(
        home.path(),
        &env,
        &[
            "note",
            "patch",
            "board/card",
            "--set",
            "status=done",
            "--expect",
            &stale,
        ],
        "",
    )
    .await;
    assert_eq!((patch.code, &patch.err["reason"]), (1, &json!("conflict")));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_write_needs_a_hash_or_create_and_sends_nothing_without() {
    let (origin, log) = fake(3, workspace).await;
    let home = tempfile::tempdir().unwrap();
    let env = [
        ("FLUFFMIND_URL", origin.as_str()),
        ("FLUFFMIND_TOKEN", "fm_agent_x"),
    ];
    let run = cli(
        home.path(),
        &env,
        &["note", "write", "alpha", "--stdin"],
        "text",
    )
    .await;
    assert_eq!(run.code, 2, "{}", run.stderr);
    // A usage mistake is JSON on stderr too.
    assert_eq!(run.err["reason"], "usage", "{}", run.stderr);
    assert!(run.err["error"].as_str().unwrap().contains("--expect"));
    let both = cli(
        home.path(),
        &env,
        &[
            "note",
            "write",
            "alpha",
            "--stdin",
            "--create",
            "--expect",
            &"a".repeat(64),
        ],
        "text",
    )
    .await;
    assert_eq!((both.code, &both.err["reason"]), (2, &json!("usage")));
    // Help and the version still print as text, exit 0.
    let help = cli(home.path(), &env, &["note", "write", "--help"], "").await;
    assert_eq!(help.code, 0);
    assert!(help.out.is_null(), "help is not JSON");
    let unknown = cli(home.path(), &env, &["agent", "nope"], "").await;
    assert_eq!((unknown.code, &unknown.err["reason"]), (2, &json!("usage")));
    let bad_hash = cli(
        home.path(),
        &env,
        &["note", "write", "alpha", "--stdin", "--expect", "abc"],
        "text",
    )
    .await;
    assert_eq!(bad_hash.code, 2);
    assert_eq!(requests(&log), []);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_env_token_goes_only_with_its_url() {
    let (origin, log) = fake(3, workspace).await;
    let home = tempfile::tempdir().unwrap();
    let alone = cli(
        home.path(),
        &[("FLUFFMIND_TOKEN", "fm_agent_env")],
        &["note", "read", "alpha"],
        "",
    )
    .await;
    assert_eq!(alone.code, 2);
    assert!(alone.err["error"]
        .as_str()
        .unwrap()
        .contains("FLUFFMIND_URL"));
    let url_alone = cli(
        home.path(),
        &[("FLUFFMIND_URL", origin.as_str())],
        &["note", "read", "alpha"],
        "",
    )
    .await;
    assert_eq!(url_alone.code, 2);
    // `--server` never takes the env token: it needs a stored one.
    let flagged = cli(
        home.path(),
        &[
            ("FLUFFMIND_URL", "https://elsewhere.example"),
            ("FLUFFMIND_TOKEN", "fm_agent_env"),
        ],
        &["note", "read", "alpha", "--server", &origin, "--vault", "v"],
        "",
    )
    .await;
    assert_eq!(flagged.code, 2);
    assert_eq!(requests(&log), []);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_credential_is_only_sent_to_its_origin() {
    let (a, log_a) = fake(3, workspace).await;
    let (b, log_b) = fake(3, workspace).await;
    let home = tempfile::tempdir().unwrap();
    let login = cli(
        home.path(),
        &[],
        &["agent", "login", "--server", &a, "--vault", "v"],
        "fm_agent_for_a\n",
    )
    .await;
    assert_eq!(login.code, 0, "{}", login.stderr);
    let on_b = cli(
        home.path(),
        &[],
        &["note", "read", "x", "--server", &b, "--vault", "v"],
        "",
    )
    .await;
    assert_eq!(on_b.code, 2);
    // B named with A's token in the environment instead: still not A's stored one.
    let env = [
        ("FLUFFMIND_URL", b.as_str()),
        ("FLUFFMIND_TOKEN", "fm_agent_for_b"),
    ];
    let with_env = cli(home.path(), &env, &["note", "read", "x"], "").await;
    assert_eq!(with_env.code, 0, "{}", with_env.stderr);
    let on_a = cli(
        home.path(),
        &env,
        &["note", "read", "x", "--server", &a, "--vault", "v"],
        "",
    )
    .await;
    assert_eq!(on_a.code, 0, "{}", on_a.stderr);
    let auths =
        |log: &Log| -> Vec<Option<String>> { requests(log).into_iter().map(|r| r.2).collect() };
    assert!(auths(&log_b)
        .iter()
        .all(|a| a.as_deref() == Some("Bearer fm_agent_for_b")));
    assert_eq!(auths(&log_b).len(), 1);
    assert!(auths(&log_a)
        .iter()
        .all(|a| a.as_deref() == Some("Bearer fm_agent_for_a")));
    assert_eq!(auths(&log_a).len(), 2, "the login's check and the read");
}

#[tokio::test(flavor = "multi_thread")]
async fn agent_login_never_takes_the_token_from_argv() {
    let (origin, log) = fake(3, workspace).await;
    let home = tempfile::tempdir().unwrap();
    for args in [
        vec![
            "agent",
            "login",
            "--server",
            &origin,
            "--vault",
            "v",
            "fm_agent_argv",
        ],
        vec![
            "agent",
            "login",
            "--server",
            &origin,
            "--vault",
            "v",
            "--token",
            "fm_agent_argv",
        ],
    ] {
        let run = cli(home.path(), &[], &args, "").await;
        assert_eq!(run.code, 2, "{args:?}: {}", run.stderr);
    }
    // Not an agent token on stdin either.
    let run = cli(
        home.path(),
        &[],
        &["agent", "login", "--server", &origin, "--vault", "v"],
        "hunter2\n",
    )
    .await;
    assert_eq!(run.code, 2);
    assert_eq!(requests(&log), []);
    // A token the server accepts for another vault (`v`) is not stored for `w`.
    let other = cli(
        home.path(),
        &[],
        &["agent", "login", "--server", &origin, "--vault", "w"],
        "fm_agent_for_v\n",
    )
    .await;
    assert_eq!(other.code, 2, "{}", other.stderr);
    assert!(other.err["error"].as_str().unwrap().contains("not w"));
    let listed = cli(home.path(), &[], &["agent", "status"], "").await;
    assert_eq!(listed.out["credentials"], json!([]));
}

/// Card A4: `agent login --desktop` turns the vault on in the data dir and stores a new
/// `cli@<host>` token for this computer's address; never for another origin.
#[tokio::test(flavor = "multi_thread")]
async fn agent_login_desktop_stores_a_new_token_for_this_computer() {
    let home = tempfile::tempdir().unwrap();
    let data = home.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    write(
        &data,
        "fluffmind.toml",
        "[[vaults]]\nid = \"notes\"\npath = \"../vaults/notes\"\n",
    );
    let data_dir = data.to_str().unwrap();
    for (args, needle) in [
        (
            vec!["agent", "login", "--desktop", "--data-dir", data_dir],
            "--vault",
        ),
        (
            vec![
                "agent",
                "login",
                "--desktop",
                "--vault",
                "notes",
                "--server",
                "https://notes.example.com",
                "--data-dir",
                data_dir,
            ],
            "loopback",
        ),
        (
            vec![
                "agent",
                "login",
                "--desktop",
                "--vault",
                "nope",
                "--data-dir",
                data_dir,
            ],
            "Unknown vault",
        ),
    ] {
        let run = cli(home.path(), &[], &args, "").await;
        assert_eq!(run.code, 2, "{args:?}: {}", run.stderr);
        assert!(run.stderr.contains(needle), "{args:?}: {}", run.stderr);
    }
    let listed = cli(home.path(), &[], &["agent", "status"], "").await;
    assert_eq!(listed.out["credentials"], json!([]));

    let run = cli(
        home.path(),
        &[],
        &[
            "agent",
            "login",
            "--desktop",
            "--vault",
            "notes",
            "--data-dir",
            data_dir,
        ],
        "",
    )
    .await;
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert_eq!(run.out["origin"], "http://127.0.0.1:8788");
    let listed = cli(home.path(), &[], &["agent", "status"], "").await;
    assert_eq!(
        listed.out["credentials"],
        json!([{ "origin": "http://127.0.0.1:8788", "vault": "notes" }])
    );
    let store = fluffmind_server::auth::Store::open(&data).unwrap();
    assert!(store.agent_enabled("notes").unwrap());
    let tokens = store.agent_tokens(Some("notes")).unwrap();
    assert_eq!(tokens.len(), 1);
    assert!(tokens[0]["name"].as_str().unwrap().starts_with("cli@"));
    assert_eq!(tokens[0]["scope"], "write");
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_ids_exit_2_before_any_request() {
    let (origin, log) = fake(3, workspace).await;
    let home = tempfile::tempdir().unwrap();
    let env = [
        ("FLUFFMIND_URL", origin.as_str()),
        ("FLUFFMIND_TOKEN", "fm_agent_x"),
    ];
    let hash = "a".repeat(64);
    for id in [
        "../secret",
        "/etc/passwd",
        "a\\b",
        "a/./b",
        ".git/config",
        "a/.hidden",
    ] {
        for args in [
            vec!["note", "read", id],
            vec!["note", "write", id, "--stdin", "--expect", &hash],
            vec!["note", "create", id, "--stdin"],
            vec!["note", "patch", id, "--set", "a=b", "--expect", &hash],
            vec!["note", "move", "ok", id],
            vec!["note", "move", id, "ok"],
            vec!["note", "query", "--folder", id],
            vec!["note", "create", "ok", "--template", id],
        ] {
            let run = cli(home.path(), &env, &args, "x").await;
            assert_eq!(run.code, 2, "{args:?}: {}", run.stderr);
        }
    }
    assert_eq!(requests(&log), []);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_redirect_exits_3_and_is_never_followed() {
    let (elsewhere, stolen) = fake(3, workspace).await;
    // `fn` pointers capture nothing: the target is read back from a static.
    static TO: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    TO.set(format!("{elsewhere}/stolen")).unwrap();
    let (origin, log) = fake(3, |_| {
        (
            StatusCode::FOUND,
            [(header::LOCATION, TO.get().unwrap().as_str())],
        )
            .into_response()
    })
    .await;
    let home = tempfile::tempdir().unwrap();
    let env = [
        ("FLUFFMIND_URL", origin.as_str()),
        ("FLUFFMIND_TOKEN", "fm_agent_x"),
    ];
    let run = cli(home.path(), &env, &["note", "read", "alpha"], "").await;
    assert_eq!(run.code, 3, "{}", run.stderr);
    assert_eq!(run.err["reason"], "redirect");
    assert_eq!(requests(&log).len(), 1);
    assert_eq!(requests(&stolen), []);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rate_limit_is_retryable_exit_3() {
    let (origin, _) = fake(3, |_| {
        (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({ "error": "Too many requests" })),
        )
            .into_response()
    })
    .await;
    let home = tempfile::tempdir().unwrap();
    let env = [
        ("FLUFFMIND_URL", origin.as_str()),
        ("FLUFFMIND_TOKEN", "fm_agent_x"),
    ];
    let run = cli(home.path(), &env, &["note", "read", "alpha"], "").await;
    assert_eq!(run.code, 3, "{}", run.stderr);
    assert_eq!(run.err["error"], "Too many requests");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_blank_variable_counts_as_unset_for_agent_status() {
    let home = tempfile::tempdir().unwrap();
    for env in [
        [("FLUFFMIND_URL", ""), ("FLUFFMIND_TOKEN", " ")],
        [("FLUFFMIND_URL", " "), ("FLUFFMIND_TOKEN", "")],
    ] {
        let run = cli(home.path(), &env, &["agent", "status"], "").await;
        assert_eq!(run.code, 0, "{}", run.stderr);
        assert_eq!(run.out["credentials"], json!([]));
    }
    // Only one of them set is still refused.
    let half = cli(
        home.path(),
        &[("FLUFFMIND_URL", ""), ("FLUFFMIND_TOKEN", "fm_agent_x")],
        &["agent", "status"],
        "",
    )
    .await;
    assert_eq!(half.code, 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_server_is_named_and_offline_is_exit_3() {
    let (origin, log) = fake(2, workspace).await;
    let home = tempfile::tempdir().unwrap();
    let env = [
        ("FLUFFMIND_URL", origin.as_str()),
        ("FLUFFMIND_TOKEN", "fm_agent_x"),
    ];
    let hash = "a".repeat(64);
    for args in [
        vec!["note", "read", "alpha"],
        vec!["note", "history", "alpha"],
        vec!["note", "restore", "alpha", "1", "--expect", &hash],
    ] {
        let run = cli(home.path(), &env, &args, "").await;
        assert_eq!(run.code, 2, "{args:?}: {}", run.stderr);
        assert_eq!(run.err["reason"], "upgrade-server");
    }
    assert_eq!(requests(&log), [], "the token is not sent to it");
    // Nothing listens on port 1.
    let offline = [
        ("FLUFFMIND_URL", "http://127.0.0.1:1"),
        ("FLUFFMIND_TOKEN", "fm_agent_x"),
    ];
    let run = cli(home.path(), &offline, &["note", "read", "alpha"], "").await;
    assert_eq!((run.code, &run.err["reason"]), (3, &json!("offline")));
    // Not an origin of ADR-025 § 6.
    let plain = [
        ("FLUFFMIND_URL", "http://example.com"),
        ("FLUFFMIND_TOKEN", "fm_agent_x"),
    ];
    assert_eq!(
        cli(home.path(), &plain, &["note", "read", "alpha"], "")
            .await
            .code,
        2
    );
}

// --- Card A6: the mapping file and the resolution (D1) ---------------------------------------

/// Writes `home`'s `credentials.toml`: `(origin, vault, token, service)` entries.
async fn store(home: &Path, entries: &[(&str, &str, &str, Option<bool>)]) {
    let listed = cli(home, &[], &["agent", "status"], "").await;
    let file = PathBuf::from(listed.out["file"].as_str().unwrap());
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let text: String = entries
        .iter()
        .map(|(origin, vault, token, service)| {
            let service = service.map_or(String::new(), |s| format!("service = {s}\n"));
            format!("[[credential]]\norigin = {origin:?}\nvault = {vault:?}\ntoken = {token:?}\n{service}")
        })
        .collect();
    std::fs::write(file, text).unwrap();
}

/// A repo (a `.git` folder) under `home` with `mapping` as its `.fluffmind.toml`.
fn repo(home: &Path, mapping: &str) -> PathBuf {
    let repo = home.join("repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::write(repo.join(".fluffmind.toml"), mapping).unwrap();
    repo
}

/// Nothing named `outbox` anywhere under `dir` (the CLI queued nothing).
fn no_outbox(dir: &Path) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        assert_ne!(entry.file_name(), "outbox", "{}", entry.path().display());
        if entry.file_type().unwrap().is_dir() {
            no_outbox(&entry.path());
        }
    }
}

/// A loopback port nothing listens on.
async fn closed_port() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    format!("http://{}", listener.local_addr().unwrap())
}

/// D1 end to end: in a mapped repo, the local agent service's entry alone serves; a server's
/// token wins over it; the mapping's `server` and `--server` pick theirs; repo paths are ids.
#[tokio::test(flavor = "multi_thread")]
async fn resolution_goes_to_a_server_else_the_local_service() {
    let (server, local) = (instance().await, instance().await);
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let dir = repo(home, "vault = \"default\"\nfolder = \"board\"\n");
    // The origin `agent status` reached.
    let status = |args: Vec<&'static str>| {
        let dir = dir.clone();
        async move {
            let all: Vec<&str> = ["agent", "status"].into_iter().chain(args).collect();
            let run = cli_in(&dir, home, &[], &all, "").await;
            assert_eq!(run.code, 0, "{}", run.stderr);
            run.out["origin"].as_str().unwrap().to_string()
        }
    };
    let local_entry = (
        local.origin.as_str(),
        "default",
        local.write_token.as_str(),
        Some(true),
    );
    store(home, &[local_entry]).await;
    assert_eq!(status(vec!["--vault", "default"]).await, local.origin);
    let card = cli_in(&dir, home, &[], &["note", "read", "board/card.md"], "").await;
    assert_eq!(card.code, 0, "{}", card.stderr);
    assert_eq!(card.out["id"], "board/card");

    let server_entry = (
        server.origin.as_str(),
        "default",
        server.write_token.as_str(),
        None,
    );
    store(home, &[local_entry, server_entry]).await;
    assert_eq!(status(vec!["--vault", "default"]).await, server.origin);
    let hash = card.out["contentHash"].as_str().unwrap();
    let patched = cli_in(
        &dir,
        home,
        &[],
        &[
            "note",
            "patch",
            "board/card.md",
            "--set",
            "status=ready",
            "--expect",
            hash,
        ],
        "",
    )
    .await;
    assert_eq!(patched.code, 0, "{}", patched.stderr);
    assert!(read(&server.vault(), "board/card.md").contains("status: ready"));
    assert!(read(&local.vault(), "board/card.md").contains("status: backlog"));
    // A repo path outside the mapped folder: refused before any request.
    let outside = cli_in(&dir, home, &[], &["note", "read", "alpha.md"], "").await;
    assert_eq!(outside.code, 2, "{}", outside.stderr);

    // `--server` with the mapping's vault, and the mapping's own `server`.
    let flagged = cli_in(
        &dir,
        home,
        &[],
        &["agent", "status", "--server", &local.origin],
        "",
    )
    .await;
    assert_eq!(
        flagged.out["origin"],
        local.origin.as_str(),
        "{}",
        flagged.stderr
    );
    std::fs::write(
        dir.join(".fluffmind.toml"),
        format!("vault = \"default\"\nserver = \"{}\"\n", local.origin),
    )
    .unwrap();
    assert_eq!(status(vec!["--vault", "default"]).await, local.origin);
}

/// A mapping file naming a server the user holds no token for: exit 2, and no stored token of
/// another origin (a server's, the local service's) is sent anywhere.
#[tokio::test(flavor = "multi_thread")]
async fn a_mapping_server_without_a_token_sends_nothing() {
    let (other, other_log) = fake(3, workspace).await;
    let (service, service_log) = fake(3, workspace).await;
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    store(
        home,
        &[
            (other.as_str(), "v", "fm_agent_other", None),
            (service.as_str(), "v", "fm_agent_local", Some(true)),
        ],
    )
    .await;
    let dir = repo(home, "vault = \"v\"\nserver = \"https://other.test\"\n");
    let run = cli_in(&dir, home, &[], &["note", "read", "x"], "").await;
    assert_eq!(run.code, 2, "{}", run.stderr);
    assert_eq!(run.err["reason"], "no-credential");
    assert!(run.err["error"]
        .as_str()
        .unwrap()
        .contains("https://other.test"));
    assert_eq!(requests(&other_log), []);
    assert_eq!(requests(&service_log), []);
}

/// `FLUFFMIND_TOKEN` goes to `FLUFFMIND_URL` only, never to the mapping file's `server`.
#[tokio::test(flavor = "multi_thread")]
async fn the_env_token_never_goes_to_the_mapping_server() {
    let (mapped, mapped_log) = fake(3, workspace).await;
    let (env_url, env_log) = fake(3, workspace).await;
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    store(home, &[(mapped.as_str(), "v", "fm_agent_stored", None)]).await;
    let dir = repo(home, &format!("vault = \"v\"\nserver = \"{mapped}\"\n"));
    let env = [
        ("FLUFFMIND_URL", env_url.as_str()),
        ("FLUFFMIND_TOKEN", "fm_agent_env"),
    ];
    let run = cli_in(&dir, home, &env, &["note", "read", "x"], "").await;
    assert_eq!(run.code, 0, "{}", run.stderr);
    // The mapping's vault is not the env token's: said, not silently used.
    assert!(
        run.err["warning"]
            .as_str()
            .is_some_and(|w| w.contains("vault `v` ignored")),
        "{}",
        run.stderr
    );
    assert_eq!(requests(&mapped_log), []);
    let auths: Vec<_> = requests(&env_log).into_iter().map(|r| r.2).collect();
    assert_eq!(auths, [Some("Bearer fm_agent_env".to_string())]);
}

/// A mapping file holding a token (a key, or a token string anywhere): exit 2, nothing sent.
#[tokio::test(flavor = "multi_thread")]
async fn a_mapping_file_with_a_token_is_refused() {
    let (origin, log) = fake(3, workspace).await;
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let env = [
        ("FLUFFMIND_URL", origin.as_str()),
        ("FLUFFMIND_TOKEN", "fm_agent_x"),
    ];
    for mapping in [
        "vault = \"v\"\ntoken = \"secret\"\n",
        "vault = \"v\"\n# fm_agent_00000000_leaked\n",
        "vault = \"v\"\nnote = \"fm_device_leaked\"\n",
    ] {
        let dir = repo(home, mapping);
        let run = cli_in(&dir, home, &env, &["note", "read", "x"], "").await;
        assert_eq!(run.code, 2, "{mapping}: {}", run.stderr);
        assert!(run.stderr.contains("never committed"), "{}", run.stderr);
    }
    assert_eq!(requests(&log), []);
    // Outside a repository (no `.git`), a planted mapping file is not read at all.
    let planted = home.join("planted");
    std::fs::create_dir(&planted).unwrap();
    std::fs::write(planted.join(".fluffmind.toml"), "token = \"x\"\n").unwrap();
    let run = cli_in(&planted, home, &env, &["note", "read", "x"], "").await;
    assert_eq!(run.code, 0, "{}", run.stderr);
}

/// PRD-052 P2: the agent service turned off (`service = false`) and nothing on its port is a
/// permission state, at once; turned on, the same silence is an outage (exit 3, retryable).
#[tokio::test(flavor = "multi_thread")]
async fn a_service_turned_off_is_a_permission_state_not_an_outage() {
    let port = closed_port().await;
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let dir = repo(home, "vault = \"v\"\n");
    store(home, &[(port.as_str(), "v", "fm_agent_x", Some(false))]).await;
    let started = std::time::Instant::now();
    let run = cli_in(&dir, home, &[], &["note", "read", "x"], "").await;
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
    assert_eq!(run.code, 2, "{}", run.stderr);
    assert_eq!(run.err["reason"], "service-off");
    assert!(run.err["error"]
        .as_str()
        .unwrap()
        .starts_with("Settings → Agents: turn on the agent service"));
    no_outbox(home);

    store(home, &[(port.as_str(), "v", "fm_agent_x", Some(true))]).await;
    let run = cli_in(&dir, home, &[], &["note", "read", "x"], "").await;
    assert_eq!((run.code, &run.err["reason"]), (3, &json!("offline")));

    // No token stored for the vault at all: Settings → Agents too.
    let none = cli_in(&dir, home, &[], &["note", "read", "x", "--vault", "w"], "").await;
    assert_eq!(
        (none.code, &none.err["reason"]),
        (2, &json!("no-credential"))
    );
    assert!(none.err["error"]
        .as_str()
        .unwrap()
        .starts_with("Settings → Agents: turn on agent access for `w`"));
    no_outbox(home);
}

/// Agent access turned off on the vault (403 `agent-off`): exit 2 at once, naming the switch.
#[tokio::test(flavor = "multi_thread")]
async fn agent_access_off_is_a_permission_state() {
    let instance = instance().await;
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    store(
        home,
        &[(
            instance.origin.as_str(),
            "default",
            instance.write_token.as_str(),
            Some(true),
        )],
    )
    .await;
    fluffmind_server::auth::Store::open(&instance.dir.path().join("data"))
        .unwrap()
        .set_agent_enabled("default", false)
        .unwrap();
    let run = cli(
        home,
        &[],
        &["note", "read", "alpha", "--vault", "default"],
        "",
    )
    .await;
    assert_eq!(run.code, 2, "{}", run.stderr);
    assert_eq!(run.err["reason"], "agent-off");
    assert_eq!(
        run.err["error"],
        "Settings → Agents: turn on agent access for `default`"
    );
    no_outbox(home);
}

/// The CLI never opens the data dir: an unreadable one (the env's and the default) changes
/// nothing.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn the_cli_opens_nothing_under_the_data_dir() {
    use std::os::unix::fs::PermissionsExt;
    let instance = instance().await;
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    store(
        home,
        &[(
            instance.origin.as_str(),
            "default",
            instance.write_token.as_str(),
            Some(true),
        )],
    )
    .await;
    let data = home.join("data");
    let default = home.join(".fluffmind");
    for dir in [&data, &default] {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("fluffmind.toml"), "").unwrap();
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o000)).unwrap();
    }
    let dir = repo(home, "vault = \"default\"\n");
    let env = [("FLUFFMIND_DATA_DIR", data.to_str().unwrap())];
    let read = cli_in(&dir, home, &env, &["note", "read", "alpha"], "").await;
    let status = cli_in(
        &dir,
        home,
        &env,
        &["agent", "status", "--vault", "default"],
        "",
    )
    .await;
    for dir in [&data, &default] {
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    assert_eq!(read.code, 0, "{}", read.stderr);
    assert_eq!(read.out["title"], "Alpha");
    assert_eq!(status.code, 0, "{}", status.stderr);
}

// --- Outbox (card A7) -------------------------------------------------------------------------

/// The CLI's state dir with only `HOME` set (`writer::state_dir`): its outbox and folder locks.
fn state_dir(home: &Path) -> PathBuf {
    match cfg!(target_os = "macos") {
        true => home.join("Library/Application Support"),
        false => home.join(".local/state"),
    }
}

fn outbox_dir(home: &Path) -> PathBuf {
    state_dir(home).join("fluffmind").join("outbox")
}

/// The entry files (not the outbox's `.lock`).
fn outbox_files(home: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(outbox_dir(home))
        .map(|files| {
            files
                .flatten()
                .map(|f| f.path())
                .filter(|p| p.extension().is_some_and(|e| e == "json"))
                .collect()
        })
        .unwrap_or_default()
}

/// Serves `app` on `origin` (a port `closed_port` gave): the server comes back.
async fn start(app: Router, origin: &str) {
    let listener = tokio::net::TcpListener::bind(origin.trim_start_matches("http://"))
        .await
        .unwrap();
    let service = app.into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, service).await });
}

/// `git -C dir args`: its stdout, `None` when it fails.
fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    output
        .status
        .success()
        .then(|| String::from_utf8(output.stdout).unwrap())
}

fn hash_of(root: &Path, rel: &str) -> String {
    fluffmind_server::vault::content_hash(&read(root, rel))
}

/// An entry file as the CLI writes one (for a full outbox, or one edited by hand).
fn entry_file(home: &Path, id: &str, origin: &str, note: &str, status: &str) {
    let entry = json!({
        "id": id, "origin": origin, "vault": "default", "op": "create", "note": note,
        "text": "x", "attempts": 1, "status": status, "createdAt": 0,
    });
    write(&outbox_dir(home), &format!("{id}.json"), &entry.to_string());
}

/// Guard: a write to a server that does not answer waits in the outbox (exit 4, 0600, no
/// token in it) and reaches the note once the server is back.
#[tokio::test(flavor = "multi_thread")]
async fn a_write_waits_in_the_outbox_until_the_server_answers() {
    let origin = closed_port().await;
    let (instance, app) = instance_app(&origin);
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let token = instance.write_token.as_str();
    store(home, &[(origin.as_str(), "default", token, None)]).await;
    let base = hash_of(&instance.vault(), "alpha.md");
    let started = std::time::Instant::now();
    let args = [
        "note", "write", "alpha", "--stdin", "--expect", &base, "--vault", "default",
    ];
    let run = cli(home, &[], &args, "# Alpha\n\nQueued.\n").await;
    assert_eq!(run.code, 4, "{}", run.stderr);
    assert!(
        started.elapsed() >= std::time::Duration::from_secs(7),
        "1 s, 2 s, 4 s"
    );
    assert_eq!(run.err["reason"], "queued");
    assert_eq!(run.err["fallbacks"], json!(["local"]), "no checkout here");
    let path = PathBuf::from(run.err["path"].as_str().unwrap());
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.contains("Queued.") && !text.contains("fm_agent_"),
        "{text}"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().unwrap()), 0o700);
    }
    assert_eq!(
        read(&instance.vault(), "alpha.md"),
        "# Alpha\n\nLink to [[projects/beta]].\n"
    );

    start(app, &origin).await;
    let read_back = cli(
        home,
        &[],
        &["note", "read", "alpha", "--vault", "default"],
        "",
    )
    .await;
    assert_eq!(read_back.code, 0, "{}", read_back.stderr);
    assert_eq!(
        read_back.out["content"], "# Alpha\n\nQueued.\n",
        "flushed first"
    );
    assert_eq!(read(&instance.vault(), "alpha.md"), "# Alpha\n\nQueued.\n");
    assert!(!path.exists(), "a settled entry goes");
}

/// Guard: one waiting change per note, keyed on the id case-folded and in NFC.
#[tokio::test(flavor = "multi_thread")]
async fn a_note_with_a_waiting_change_takes_no_other() {
    let origin = closed_port().await;
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    store(home, &[(origin.as_str(), "default", "fm_agent_x", None)]).await;
    let target = ["--vault", "default"];
    let moved = cli(
        home,
        &[],
        &[&["note", "move", "docs/A", "Café"][..], &target].concat(),
        "",
    )
    .await;
    assert_eq!(
        (moved.code, &moved.err["reason"]),
        (4, &json!("queued")),
        "{}",
        moved.stderr
    );
    assert_eq!(moved.err["fallbacks"], json!([]), "a move carries no text");
    for id in ["docs/a", "DOCS/A", "cafe\u{301}"] {
        let args = [&["note", "write", id, "--stdin", "--create"][..], &target].concat();
        let started = std::time::Instant::now();
        let run = cli(home, &[], &args, "x").await;
        assert_eq!(
            (run.code, &run.err["reason"]),
            (4, &json!("pending")),
            "{id}: {}",
            run.stderr
        );
        assert_eq!(run.err["queued"], moved.err["queued"]);
        // Never read as kept: the agent must run it again later.
        assert_eq!(run.err["kept"], false);
        assert!(run.err["error"]
            .as_str()
            .unwrap()
            .starts_with("This change was NOT kept"));
        assert!(
            started.elapsed() < std::time::Duration::from_secs(1),
            "nothing retried"
        );
    }
    assert_eq!(outbox_files(home).len(), 1);
}

/// Guard: `--git` commits on a local branch of its own with plumbing (the user's branch, HEAD,
/// index and working tree untouched, a dirty tree included; nothing pushed); the replay deletes
/// it, unless the user moved it.
#[tokio::test(flavor = "multi_thread")]
async fn the_git_fallback_keeps_the_users_branch_and_is_settled_by_the_replay() {
    let origin = closed_port().await;
    let (instance, app) = instance_app(&origin);
    let vault = instance.vault();
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let token = instance.write_token.as_str();
    store(home, &[(origin.as_str(), "default", token, None)]).await;
    let repo = home.join("repo");
    std::fs::create_dir(&repo).unwrap();
    let ok = |args: &[&str]| git(&repo, args).unwrap_or_else(|| panic!("git {args:?}"));
    ok(&["init", "-q", "-b", "main"]);
    ok(&["config", "user.email", "dev@example.com"]);
    ok(&["config", "user.name", "Dev"]);
    ok(&["config", "commit.gpgsign", "false"]);
    write(
        &repo,
        ".fluffmind.toml",
        "vault = \"default\"\nfolder = \"board\"\n",
    );
    write(&repo, "board/card.md", &read(&vault, "board/card.md"));
    ok(&["add", "-A"]);
    ok(&["commit", "-q", "-m", "init"]);
    let main = ok(&["rev-parse", "main"]);
    ok(&["checkout", "-q", "-b", "feature"]);
    write(&repo, "board/card.md", "dirty\n");
    write(&repo, "scratch.txt", "untracked\n");
    let before = (ok(&["rev-parse", "HEAD"]), ok(&["status", "--porcelain"]));

    let base = hash_of(&vault, "board/card.md");
    let card_text = "---\nstatus: ready\n---\n# Card\n";
    let args = [
        "note",
        "write",
        "board/card.md",
        "--stdin",
        "--expect",
        &base,
    ];
    let card = cli_in(&repo, home, &[], &args, card_text).await;
    assert_eq!(card.code, 4, "{}", card.stderr);
    assert_eq!(
        card.err["fallbacks"],
        json!(["git", "local"]),
        "git first (R2)"
    );
    let args = ["note", "write", "board/other.md", "--stdin", "--create"];
    let other = cli_in(&repo, home, &[], &args, "# Other\n").await;
    assert_eq!(other.code, 4, "{}", other.stderr);
    let (card_id, other_id) = (
        card.err["queued"].as_str().unwrap(),
        other.err["queued"].as_str().unwrap(),
    );

    // The user's confirmation, else nothing.
    let no = cli_in(
        &repo,
        home,
        &[],
        &["outbox", "apply", card_id, "--git"],
        "n\n",
    )
    .await;
    assert_eq!((no.code, &no.err["reason"]), (1, &json!("not-confirmed")));
    assert_eq!(
        git(&repo, &["branch", "--list", "fluffmind-outbox/*"]).unwrap(),
        ""
    );
    for id in [card_id, other_id] {
        let run = cli_in(&repo, home, &[], &["outbox", "apply", id, "--git"], "y\n").await;
        assert_eq!(run.code, 0, "{}", run.stderr);
        assert_eq!(run.out["status"], "applied-git");
    }
    assert_eq!(
        (ok(&["rev-parse", "HEAD"]), ok(&["status", "--porcelain"])),
        before
    );
    assert_eq!(ok(&["symbolic-ref", "HEAD"]), "refs/heads/feature\n");
    assert_eq!(read(&repo, "board/card.md"), "dirty\n");
    let card_branch = format!("fluffmind-outbox/{card_id}");
    let other_branch = format!("fluffmind-outbox/{other_id}");
    for (branch, path, text) in [
        (&card_branch, "board/card.md", card_text),
        (&other_branch, "board/other.md", "# Other\n"),
    ] {
        let changed = ok(&["diff-tree", "--no-commit-id", "--name-only", "-r", branch]);
        assert_eq!(changed, format!("{path}\n"), "only the mapped path");
        assert_eq!(ok(&["rev-parse", &format!("{branch}^")]), main);
        assert_eq!(ok(&["show", &format!("{branch}:{path}")]), text);
    }
    let message = ok(&["log", "-1", "--format=%B", &card_branch]);
    assert!(
        message.contains(&format!("Fluffmind-Outbox: {card_id} base={base}")),
        "{message}"
    );
    assert_eq!(ok(&["remote"]), "", "nothing pushed anywhere");
    // Not twice.
    let again = cli_in(
        &repo,
        home,
        &[],
        &["outbox", "apply", card_id, "--git", "--yes"],
        "",
    )
    .await;
    assert_eq!(
        (again.code, &again.err["reason"]),
        (1, &json!("no-fallback"))
    );

    // The user moves one branch; the server comes back.
    ok(&["branch", "-f", &other_branch, "main"]);
    start(app, &origin).await;
    let retry = cli_in(&repo, home, &[], &["outbox", "retry"], "").await;
    assert_eq!(retry.code, 0, "{}", retry.stderr);
    assert_eq!(read(&vault, "board/card.md"), card_text);
    assert_eq!(read(&vault, "board/other.md"), "# Other\n");
    assert!(
        git(&repo, &["rev-parse", "--verify", "-q", &card_branch]).is_none(),
        "deleted"
    );
    assert!(
        git(&repo, &["rev-parse", "--verify", "-q", &other_branch]).is_some(),
        "kept"
    );
    let list = cli_in(&repo, home, &[], &["outbox", "list"], "").await;
    let entries = list.out["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(entries[0]["id"], other_id);
    assert_eq!(entries[0]["status"], "settled");
    assert!(
        entries[0]["notice"].as_str().unwrap().contains("was moved"),
        "{entries:?}"
    );
}

/// Guard: `--local` is refused while an instance holds the vault folder (A1's lock); without
/// one it writes through the vault guards (a `..` id, a symlinked folder: refused), and the
/// replay finds the text there.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn the_local_fallback_takes_the_folder_lock_and_the_vault_guards() {
    let origin = closed_port().await;
    let (instance, app) = instance_app(&origin);
    let vault = instance.vault();
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let token = instance.write_token.as_str();
    store(home, &[(origin.as_str(), "default", token, None)]).await;
    let base = hash_of(&vault, "alpha.md");
    let args = [
        "note", "write", "alpha", "--stdin", "--expect", &base, "--vault", "default",
    ];
    let run = cli(home, &[], &args, "# Alpha\n\nLocal.\n").await;
    assert_eq!(run.code, 4, "{}", run.stderr);
    let id = run.err["queued"].as_str().unwrap().to_string();
    let data = home.join("data");
    write(
        &data,
        "fluffmind.toml",
        &format!(
            "[[vaults]]\nid = \"default\"\npath = {:?}\n",
            vault.to_str().unwrap()
        ),
    );
    let data = data.to_str().unwrap().to_string();
    let apply = |id: String| {
        let data = data.clone();
        async move {
            let args = [
                "outbox",
                "apply",
                &id,
                "--local",
                "--yes",
                "--data-dir",
                &data,
            ];
            cli(home, &[], &args, "").await
        }
    };

    let locks = fluffmind_server::writer::FolderLocks {
        dir: state_dir(home).join("fluffmind").join("locks"),
        holder: "http://127.0.0.1:8788".into(),
    };
    let held = locks
        .acquire(&std::fs::canonicalize(&vault).unwrap())
        .unwrap();
    assert!(held.is_some());
    let refused = apply(id.clone()).await;
    assert_eq!(
        (refused.code, &refused.err["reason"]),
        (2, &json!("vault-in-use")),
        "{}",
        refused.stderr
    );
    assert_eq!(
        read(&vault, "alpha.md"),
        "# Alpha\n\nLink to [[projects/beta]].\n"
    );
    drop(held);
    // A folder that is not there is no lock held: another reason.
    let gone = home.join("gone");
    write(
        &gone,
        "fluffmind.toml",
        "[[vaults]]\nid = \"default\"\npath = \"/nonexistent/vault\"\n",
    );
    let args = [
        "outbox",
        "apply",
        &id,
        "--local",
        "--yes",
        "--data-dir",
        gone.to_str().unwrap(),
    ];
    let missing = cli(home, &[], &args, "").await;
    assert_eq!(missing.code, 2, "{}", missing.stderr);
    assert_ne!(missing.err["reason"], "vault-in-use", "{}", missing.stderr);

    let applied = apply(id.clone()).await;
    assert_eq!(applied.code, 0, "{}", applied.stderr);
    assert_eq!(applied.out["status"], "applied-local");
    assert_eq!(read(&vault, "alpha.md"), "# Alpha\n\nLocal.\n");

    // Entries edited by hand go through the same guards.
    let outside = home.join("outside");
    std::fs::create_dir(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, vault.join("linked")).unwrap();
    for (bad, note) in [
        ("19700101-000000-0000000a", "../escape"),
        ("19700101-000000-0000000b", "linked/x"),
    ] {
        entry_file(home, bad, &origin, note, "queued");
        let run = apply(bad.into()).await;
        assert_ne!(run.code, 0, "{note}");
    }
    assert!(!instance.dir.path().join("escape.md").exists());
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);

    // The instance is back: the text is there already, the entry is settled.
    start(app, &origin).await;
    let retry = cli(home, &[], &["outbox", "retry", &id], "").await;
    assert_eq!(retry.code, 0, "{}", retry.stderr);
    assert!(!outbox_dir(home).join(format!("{id}.json")).exists());
    assert_eq!(read(&vault, "alpha.md"), "# Alpha\n\nLocal.\n");
}

/// Guard: a replay over a changed base keeps the agent's text as a conflict copy, made through
/// the API; the note keeps its new text.
#[tokio::test(flavor = "multi_thread")]
async fn a_replay_over_a_changed_base_saves_a_conflict_copy() {
    let origin = closed_port().await;
    let (instance, app) = instance_app(&origin);
    let vault = instance.vault();
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let token = instance.write_token.as_str();
    store(home, &[(origin.as_str(), "default", token, None)]).await;
    let base = hash_of(&vault, "alpha.md");
    let args = [
        "note", "write", "alpha", "--stdin", "--expect", &base, "--vault", "default",
    ];
    let run = cli(home, &[], &args, "# Alpha\n\nAgent.\n").await;
    assert_eq!(run.code, 4, "{}", run.stderr);
    write(&vault, "alpha.md", "# Alpha\n\nOwner, meanwhile.\n");

    start(app, &origin).await;
    let retry = cli(home, &[], &["outbox", "retry"], "").await;
    assert_eq!(retry.code, 0, "{}", retry.stderr);
    assert!(
        retry
            .stderr
            .contains("kept next to it as alpha.conflict-agent-"),
        "{}",
        retry.stderr
    );
    let entry = &retry.out["entries"][0];
    assert_eq!(entry["status"], "conflict", "{entry}");
    let copy = entry["conflict"].as_str().unwrap();
    assert!(copy.starts_with("alpha.conflict-agent-"), "{copy}");
    assert_eq!(read(&vault, &format!("{copy}.md")), "# Alpha\n\nAgent.\n");
    assert_eq!(read(&vault, "alpha.md"), "# Alpha\n\nOwner, meanwhile.\n");
    // The note takes changes again.
    let base = hash_of(&vault, "alpha.md");
    let args = [
        "note", "write", "alpha", "--stdin", "--expect", &base, "--vault", "default",
    ];
    let next = cli(home, &[], &args, "# Alpha\n\nMerged.\n").await;
    assert_eq!(next.code, 0, "{}", next.stderr);
}

#[tokio::test(flavor = "multi_thread")]
async fn history_and_restore_follow_the_exit_codes() {
    let instance = instance().await;
    let vault = instance.vault();
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let env = [
        ("FLUFFMIND_URL", instance.origin.as_str()),
        ("FLUFFMIND_TOKEN", instance.write_token.as_str()),
    ];
    let reader = [
        ("FLUFFMIND_URL", instance.origin.as_str()),
        ("FLUFFMIND_TOKEN", instance.read_token.as_str()),
    ];
    let original = read(&vault, "alpha.md");
    let base = hash_of(&vault, "alpha.md");
    let args = ["note", "write", "alpha", "--stdin", "--expect", &base];
    let written = cli(home, &env, &args, "# Alpha\n\nv2\n").await;
    assert_eq!(written.code, 0, "{}", written.stderr);

    let listed = cli(home, &reader, &["note", "history", "alpha"], "").await;
    assert_eq!(listed.code, 0, "{}", listed.stderr);
    let id = listed.out["versions"][0]["id"].to_string();
    let now = hash_of(&vault, "alpha.md");
    let restore = ["note", "restore", "alpha", &id, "--expect", &now];
    let refused = cli(home, &reader, &restore, "").await;
    assert_eq!(refused.code, 2, "{}", refused.stderr);
    let args = ["note", "restore", "alpha", &id, "--expect", &base];
    let stale = cli(home, &env, &args, "").await;
    assert_eq!((stale.code, &stale.err["reason"]), (1, &json!("conflict")));
    assert_eq!(stale.err["contentHash"], now.as_str());
    let restored = cli(home, &env, &restore, "").await;
    assert_eq!(restored.code, 0, "{}", restored.stderr);
    assert_eq!(read(&vault, "alpha.md"), original);
}

/// Guard: a restore through an outage is kept as a version id and a base hash, has no fallback,
/// and on replay is sent as is; a 409 is reported and the entry dropped.
#[tokio::test(flavor = "multi_thread")]
async fn a_restore_waits_in_the_outbox_and_a_conflict_drops_it() {
    use tower::ServiceExt;
    let origin = closed_port().await;
    let (instance, app) = instance_app(&origin);
    let vault = instance.vault();
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let token = instance.write_token.as_str();
    store(home, &[(origin.as_str(), "default", token, None)]).await;
    // Versions 1 and 2: each note's text before these writes.
    let original = read(&vault, "alpha.md");
    for note in ["alpha", "projects/beta"] {
        let request = Request::put(format!("/core/v1/vaults/default/notes/{note}"))
            .header(header::HOST, "127.0.0.1")
            .header(header::CONTENT_TYPE, "application/json")
            .body(axum::body::Body::from(r#"{"content":"v2\n"}"#))
            .unwrap();
        let answer = app.clone().oneshot(request).await.unwrap();
        assert!(answer.status().is_success(), "{}", answer.status());
    }
    let mut ids = Vec::new();
    for (note, version) in [("alpha", "1"), ("projects/beta", "2")] {
        let base = hash_of(&vault, &format!("{note}.md"));
        let args = [
            "note", "restore", note, version, "--expect", &base, "--vault", "default",
        ];
        let run = cli(home, &[], &args, "").await;
        assert_eq!(run.code, 4, "{}", run.stderr);
        assert_eq!(run.err["fallbacks"], json!([]));
        let kept = std::fs::read_to_string(run.err["path"].as_str().unwrap()).unwrap();
        assert!(kept.contains(&base) && !kept.contains("\"text\""), "{kept}");
        ids.push(run.err["queued"].as_str().unwrap().to_string());
    }
    for how in ["--git", "--local"] {
        let run = cli(home, &[], &["outbox", "apply", &ids[0], how, "--yes"], "").await;
        assert_eq!(
            (run.code, &run.err["reason"]),
            (2, &json!("needs-server")),
            "{how}: {}",
            run.stderr
        );
    }
    write(&vault, "projects/beta.md", "Owner, meanwhile.\n");

    start(app, &origin).await;
    let retry = cli(home, &[], &["outbox", "retry"], "").await;
    assert_eq!(retry.code, 0, "{}", retry.stderr);
    assert!(
        retry.stderr.contains("`note restore`") && retry.stderr.contains("(conflict)"),
        "{}",
        retry.stderr
    );
    assert_eq!(retry.out["entries"], json!([]));
    assert_eq!(read(&vault, "alpha.md"), original);
    assert_eq!(read(&vault, "projects/beta.md"), "Owner, meanwhile.\n");
}

/// A restore whose answer never came back is found by the version's hash, not sent twice.
#[tokio::test(flavor = "multi_thread")]
async fn a_restore_whose_answer_never_came_is_not_sent_twice() {
    let hash = fluffmind_server::vault::content_hash("old\n");
    let versions = hash.clone();
    let app = Router::new()
        .route(
            "/health",
            get(|| async { Json(json!({ "ok": true, "app": "fluffmind", "agentApi": 3 })) }),
        )
        .route(
            "/api/agent/notes/n",
            get(move || async move { Json(json!({ "id": "n", "contentHash": hash })) }),
        )
        .route(
            "/api/agent/versions",
            get(
                move || async move { Json(json!({ "versions": [{ "id": 7, "hash": versions }] })) },
            ),
        )
        .route(
            "/api/agent/versions/7/restore",
            axum::routing::post(|| async {
                std::future::pending::<()>().await;
                ""
            }),
        );
    let origin = serve(app).await;
    let home = tempfile::tempdir().unwrap();
    let env = [
        ("FLUFFMIND_URL", origin.as_str()),
        ("FLUFFMIND_TOKEN", "fm_agent_x"),
    ];
    let base = "a".repeat(64);
    let args = ["note", "restore", "n", "7", "--expect", &base];
    let run = cli(home.path(), &env, &args, "").await;
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert_eq!(run.out["landed"], true);
    assert_eq!(outbox_files(home.path()), Vec::<PathBuf>::new());
}

/// Guard: a full outbox keeps nothing (exit 2 `outbox-full`).
#[tokio::test(flavor = "multi_thread")]
async fn a_full_outbox_keeps_nothing() {
    let origin = closed_port().await;
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    store(home, &[(origin.as_str(), "default", "fm_agent_x", None)]).await;
    for i in 0..500 {
        entry_file(
            home,
            &format!("19700101-000000-{i:08x}"),
            &origin,
            &format!("n{i}"),
            "conflict",
        );
    }
    let args = [
        "note", "write", "alpha", "--stdin", "--create", "--vault", "default",
    ];
    let run = cli(home, &[], &args, "x").await;
    assert_eq!(
        (run.code, &run.err["reason"]),
        (2, &json!("outbox-full")),
        "{}",
        run.stderr
    );
    assert_eq!(outbox_files(home).len(), 500);
}

/// Review of #356: commands run at once (flushes, `outbox retry`) replay an entry once, under
/// the outbox lock: no spurious conflict copy, no entry saved back after it settled.
#[tokio::test(flavor = "multi_thread")]
async fn concurrent_commands_replay_an_entry_once() {
    let origin = closed_port().await;
    let (instance, app) = instance_app(&origin);
    let vault = instance.vault();
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let token = instance.write_token.as_str();
    store(home, &[(origin.as_str(), "default", token, None)]).await;
    let base = hash_of(&vault, "alpha.md");
    let args = [
        "note", "write", "alpha", "--stdin", "--expect", &base, "--vault", "default",
    ];
    let run = cli(home, &[], &args, "# Alpha\n\nOnce.\n").await;
    assert_eq!(run.code, 4, "{}", run.stderr);

    start(app, &origin).await;
    let reading = ["note", "read", "alpha", "--vault", "default"];
    let retry = ["outbox", "retry"];
    let runs = tokio::join!(
        cli(home, &[], &reading, ""),
        cli(home, &[], &retry, ""),
        cli(home, &[], &reading, ""),
        cli(home, &[], &retry, ""),
        cli(home, &[], &reading, ""),
        cli(home, &[], &retry, ""),
    );
    for run in [runs.0, runs.1, runs.2, runs.3, runs.4, runs.5] {
        assert_eq!(run.code, 0, "{}", run.stderr);
    }
    assert_eq!(read(&vault, "alpha.md"), "# Alpha\n\nOnce.\n");
    let copies: Vec<_> = std::fs::read_dir(&vault)
        .unwrap()
        .flatten()
        .filter(|f| f.file_name().to_string_lossy().contains(".conflict-agent-"))
        .collect();
    assert!(copies.is_empty(), "{copies:?}");
    assert_eq!(outbox_files(home), Vec::<PathBuf>::new());
}

/// A fake whose first `PUT` of note `n` lands but never answers; a second one is a 409.
async fn lands_without_answer() -> String {
    use std::sync::atomic::{AtomicBool, Ordering};
    let landed = Arc::new(AtomicBool::new(false));
    let seen = landed.clone();
    let hash = |text: &str| fluffmind_server::vault::content_hash(text);
    let app = Router::new()
        .route(
            "/health",
            get(|| async { Json(json!({ "ok": true, "app": "fluffmind", "agentApi": 3 })) }),
        )
        .route(
            "/api/agent/notes/n",
            get(move || {
                let text = if seen.load(Ordering::SeqCst) {
                    "new\n"
                } else {
                    "old\n"
                };
                async move { Json(json!({ "id": "n", "contentHash": hash(text) })) }
            })
            .put(move || {
                let first = !landed.swap(true, Ordering::SeqCst);
                async move {
                    if first {
                        std::future::pending::<()>().await;
                    }
                    let body = json!({ "error": "changed", "reason": "conflict" });
                    (StatusCode::CONFLICT, Json(body)).into_response()
                }
            }),
        );
    serve(app).await
}

/// Review of #356: a write whose answer never came back (a timeout) is read before it is sent
/// again: it landed, so it is a success, not a 409.
#[tokio::test(flavor = "multi_thread")]
async fn a_write_whose_answer_never_came_is_not_sent_twice() {
    let origin = lands_without_answer().await;
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let env = [
        ("FLUFFMIND_URL", origin.as_str()),
        ("FLUFFMIND_TOKEN", "fm_agent_x"),
    ];
    let base = fluffmind_server::vault::content_hash("old\n");
    let started = std::time::Instant::now();
    let args = ["note", "write", "n", "--stdin", "--expect", &base];
    let run = cli(home, &env, &args, "new\n").await;
    assert_eq!(run.code, 0, "{}", run.stderr);
    assert_eq!(run.out["landed"], true);
    assert_eq!(
        run.out["contentHash"],
        fluffmind_server::vault::content_hash("new\n")
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
    assert_eq!(outbox_files(home), Vec::<PathBuf>::new());
}

/// Review of #356: a server that accepts and never answers holds a write for the retry budget
/// (15 s), not minutes, and a later command on another server does not wait on its entry.
#[tokio::test(flavor = "multi_thread")]
async fn a_server_that_hangs_holds_an_agent_seconds_not_minutes() {
    let hanging = serve(Router::new().fallback(|| async {
        std::future::pending::<()>().await;
        ""
    }))
    .await;
    let instance = instance().await;
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let token = instance.write_token.as_str();
    store(
        home,
        &[
            (hanging.as_str(), "slow", "fm_agent_x", None),
            (instance.origin.as_str(), "default", token, None),
        ],
    )
    .await;
    let started = std::time::Instant::now();
    let args = [
        "note", "write", "n", "--stdin", "--create", "--vault", "slow",
    ];
    let run = cli(home, &[], &args, "x").await;
    assert_eq!(
        (run.code, &run.err["reason"]),
        (4, &json!("queued")),
        "{}",
        run.stderr
    );
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    let started = std::time::Instant::now();
    let other = ["note", "read", "alpha", "--vault", "default"];
    let read_back = cli(home, &[], &other, "").await;
    assert_eq!(read_back.code, 0, "{}", read_back.stderr);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
}
