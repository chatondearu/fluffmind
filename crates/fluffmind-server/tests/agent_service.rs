//! The agent service switch (card A5, PRD-052 § 5, ADR-034 § 9): registration files written and
//! removed, Homebrew's never touched, `credentials.toml` marked, and the handover from the
//! window's server to the service (one holder of the vault folder locks at a time). The OS
//! commands are recorded by a fake `Runner`: never a real `launchctl`, `schtasks` or
//! `systemctl`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use fluffmind_server::agent::CliLink;
use fluffmind_server::config::VaultEntry;
use fluffmind_server::server::{router, Config};
use fluffmind_server::service::{AgentService, Cmd, Handover, Os, Paths, Program, Runner, Setup};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedReceiver;
use tower::ServiceExt;

const ORIGIN: &str = "http://127.0.0.1:8788";
const ROUTE: &str = "/api/system/agent-service";

type Hook = Box<dyn Fn(&Cmd) -> Result<(), String> + Send + Sync>;

/// Records every command; `hook` plays the OS.
#[derive(Default)]
struct Fake {
    ran: Mutex<Vec<String>>,
    hook: Option<Hook>,
}

impl Runner for Fake {
    fn run(&self, cmd: &Cmd) -> Result<(), String> {
        self.ran
            .lock()
            .unwrap()
            .push(format!("{} {}", cmd.program, cmd.args.join(" ")));
        self.hook.as_ref().map_or(Ok(()), |hook| hook(cmd))
    }
}

impl Fake {
    fn ran(&self) -> Vec<String> {
        self.ran.lock().unwrap().clone()
    }
}

struct Desktop {
    root: tempfile::TempDir,
    credentials: PathBuf,
    paths: Paths,
    fake: Arc<Fake>,
    handovers: UnboundedReceiver<Handover>,
    app: Router,
}

impl Desktop {
    fn plist(&self) -> &Path {
        &self.paths.ours
    }

    /// Homebrew's current label in the user's LaunchAgents (the owner's Mac).
    fn homebrew(&self) -> &Path {
        &self.paths.homebrew[0]
    }
}

/// A port nothing listens on (bound, then let go).
fn closed_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn program(root: &Path) -> Program {
    Program {
        // A file that exists: the service's binary is there.
        binary: PathBuf::from(env!("CARGO_BIN_EXE_fluffmind")),
        data_dir: root.join("data"),
        host: "127.0.0.1".into(),
        // Never this machine's 8788: no other fluffmind answers there.
        port: closed_port(),
        path: None,
        user: String::new(),
    }
}

/// An open solo desktop instance (macOS files, in a temporary home); `itself`: it is the
/// service; `tweak` changes its config (a server install, an open one).
fn desktop(itself: bool, tweak: impl FnOnce(&mut Config)) -> Desktop {
    desktop_on(Os::MacOs, itself, Arc::new(Fake::default()), |_| {}, tweak)
}

/// `desktop` on `os`, with `runner` playing it and `program` changed by `change`.
fn desktop_on(
    os: Os,
    itself: bool,
    fake: Arc<Fake>,
    change: impl FnOnce(&mut Program),
    tweak: impl FnOnce(&mut Config),
) -> Desktop {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    let vault = root.path().join("vaults/notes");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&vault).unwrap();
    let agents = root.path().join("home/Library/LaunchAgents");
    let paths = Paths {
        ours: agents.join("io.github.chatondearu.fluffmind.agent.plist"),
        homebrew: fluffmind_server::service::homebrew_files(
            Os::MacOs,
            &agents,
            &root.path().join("Library/LaunchDaemons"),
        ),
    };
    let mut program = program(root.path());
    change(&mut program);
    let (service, handovers) = AgentService::new(Setup {
        os,
        paths: paths.clone(),
        program,
        uid: 501,
        itself,
        runner: fake.clone(),
    });
    let credentials = root.path().join("config/fluffmind/credentials.toml");
    let mut config = Config {
        vaults: vec![VaultEntry {
            id: "notes".into(),
            path: vault,
            ..Default::default()
        }],
        data_dir: Some(data),
        cli_link: Some(CliLink {
            origin: ORIGIN.into(),
            credentials: credentials.clone(),
            name: "cli@laptop".into(),
        }),
        agent_service: Some(service),
        ..Default::default()
    };
    tweak(&mut config);
    let app = router(config).unwrap();
    Desktop {
        root,
        credentials,
        paths,
        fake,
        handovers,
        app,
    }
}

async fn call(app: &Router, method: Method, body: Option<Value>) -> (StatusCode, Value) {
    call_with(app, method, body, &[]).await
}

async fn call_with(
    app: &Router,
    method: Method,
    body: Option<Value>,
    headers: &[(&str, &str)],
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method.clone()).uri(ROUTE);
    if method != Method::GET {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
    let response = app
        .clone()
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// `(origin, vault, service)` of every `credentials.toml` entry.
fn marks(path: &Path) -> Vec<(String, String, Option<bool>)> {
    let file: toml::Value = toml::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    file["credential"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["origin"].as_str().unwrap().into(),
                c["vault"].as_str().unwrap().into(),
                c.get("service").and_then(toml::Value::as_bool),
            )
        })
        .collect()
}

fn store_credentials(d: &Desktop) {
    std::fs::create_dir_all(d.credentials.parent().unwrap()).unwrap();
    let text = format!(
        "[[credential]]\norigin = \"{ORIGIN}\"\nvault = \"notes\"\ntoken = \"fm_agent_a\"\n\n[[credential]]\norigin = \"https://x.example\"\nvault = \"notes\"\ntoken = \"fm_agent_b\"\n"
    );
    std::fs::write(&d.credentials, text).unwrap();
}

#[tokio::test]
async fn on_registers_the_launch_agent_and_hands_over() {
    let mut d = desktop(false, |_| {});
    store_credentials(&d);
    let (status, off) = call(&d.app, Method::GET, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        off,
        json!({ "on": false, "managedBy": null, "state": "stopped", "binary": env!("CARGO_BIN_EXE_fluffmind"), "homebrew": false })
    );

    let (status, on) = call(&d.app, Method::PUT, Some(json!({ "on": true }))).await;
    assert_eq!(status, StatusCode::OK, "{on}");
    // This server answered: the service is not up yet (the handover starts it).
    assert_eq!(
        (&on["on"], &on["managedBy"], &on["state"]),
        (&json!(true), &json!("fluffmind"), &json!("stopped"))
    );
    let plist = std::fs::read_to_string(d.plist()).unwrap();
    assert!(
        plist.contains("<string>--agent-service</string>"),
        "{plist}"
    );
    assert!(plist.contains(env!("CARGO_BIN_EXE_fluffmind")));
    assert_eq!(d.handovers.try_recv().unwrap(), Handover::On);
    // The OS start is the handover's, after this server stopped (`supervise`).
    assert_eq!(d.fake.ran(), Vec::<String>::new());
    assert_eq!(
        marks(&d.credentials),
        [
            (ORIGIN.into(), "notes".into(), Some(true)),
            ("https://x.example".into(), "notes".into(), None),
        ]
    );
    // A bad body changes nothing.
    let (status, _) = call(&d.app, Method::PUT, Some(json!({ "on": "yes" }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn off_removes_the_registration_and_unmarks_the_credentials() {
    let d = desktop(false, |_| {});
    store_credentials(&d);
    call(&d.app, Method::PUT, Some(json!({ "on": true }))).await;
    let (status, off) = call(&d.app, Method::PUT, Some(json!({ "on": false }))).await;
    assert_eq!(status, StatusCode::OK, "{off}");
    assert_eq!(off["on"], false);
    assert!(!d.plist().exists(), "nothing left registered");
    assert_eq!(
        d.fake.ran(),
        ["launchctl bootout gui/501/io.github.chatondearu.fluffmind.agent"]
    );
    assert_eq!(marks(&d.credentials)[0].2, Some(false));
    // Off again runs nothing, but clears a mark a service that did not start left behind.
    let marked = std::fs::read_to_string(&d.credentials)
        .unwrap()
        .replace("service = false", "service = true");
    std::fs::write(&d.credentials, marked).unwrap();
    let (status, _) = call(&d.app, Method::PUT, Some(json!({ "on": false }))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(d.fake.ran().len(), 1);
    assert_eq!(marks(&d.credentials)[0].2, Some(false));
}

#[tokio::test]
async fn the_service_turned_off_unregisters_after_it_stops_serving() {
    let mut d = desktop(true, |_| {});
    std::fs::create_dir_all(d.plist().parent().unwrap()).unwrap();
    let text = fluffmind_server::service::render(Os::MacOs, &program(d.root.path()));
    std::fs::write(d.plist(), text).unwrap();
    let (_, on) = call(&d.app, Method::GET, None).await;
    assert_eq!(on["state"], "running", "{on}");
    // On again from the service itself: nothing to do.
    let (status, _) = call(&d.app, Method::PUT, Some(json!({ "on": true }))).await;
    assert_eq!(status, StatusCode::OK);
    assert!(d.handovers.try_recv().is_err());

    let (status, off) = call(&d.app, Method::PUT, Some(json!({ "on": false }))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(off["on"], false);
    // It answers first: the commands run once it stopped serving (`supervise`), then it exits.
    assert_eq!(d.handovers.try_recv().unwrap(), Handover::Off);
    assert_eq!(d.fake.ran(), Vec::<String>::new());
}

#[tokio::test]
async fn a_homebrew_service_is_shown_and_never_doubled() {
    let d = desktop(false, |_| {});
    std::fs::create_dir_all(d.homebrew().parent().unwrap()).unwrap();
    std::fs::write(d.homebrew(), "<plist/>").unwrap();
    let (_, status) = call(&d.app, Method::GET, None).await;
    assert_eq!(
        status,
        json!({ "on": true, "managedBy": "homebrew", "state": "running", "binary": null, "homebrew": true })
    );
    for on in [true, false] {
        let (code, body) = call(&d.app, Method::PUT, Some(json!({ "on": on }))).await;
        assert_eq!(code, StatusCode::CONFLICT);
        assert_eq!(body["reason"], "homebrew");
    }
    assert!(!d.plist().exists(), "no second service");
    assert_eq!(std::fs::read_to_string(d.homebrew()).unwrap(), "<plist/>");
    assert_eq!(d.fake.ran(), Vec::<String>::new());
}

#[tokio::test]
async fn a_missing_binary_or_two_services_is_broken() {
    let d = desktop(false, |_| {});
    std::fs::create_dir_all(d.plist().parent().unwrap()).unwrap();
    let mut moved = program(d.root.path());
    moved.binary = d.root.path().join("gone/fluffmind");
    std::fs::write(
        d.plist(),
        fluffmind_server::service::render(Os::MacOs, &moved),
    )
    .unwrap();
    let (_, status) = call(&d.app, Method::GET, None).await;
    assert_eq!(status["state"], "broken");
    assert_eq!(
        status["binary"],
        d.root.path().join("gone/fluffmind").display().to_string()
    );

    // Turn off and on again registers this binary.
    call(&d.app, Method::PUT, Some(json!({ "on": false }))).await;
    call(&d.app, Method::PUT, Some(json!({ "on": true }))).await;
    let plist = std::fs::read_to_string(d.plist()).unwrap();
    assert!(plist.contains(env!("CARGO_BIN_EXE_fluffmind")), "{plist}");

    // Homebrew's registered as well: broken, both named; off removes ours only.
    std::fs::write(d.homebrew(), "<plist/>").unwrap();
    let (_, both) = call(&d.app, Method::GET, None).await;
    assert_eq!(
        (&both["managedBy"], &both["state"], &both["homebrew"]),
        (&json!("fluffmind"), &json!("broken"), &json!(true))
    );
    let (code, _) = call(&d.app, Method::PUT, Some(json!({ "on": false }))).await;
    assert_eq!(code, StatusCode::OK);
    assert!(!d.plist().exists() && d.homebrew().exists());
}

#[tokio::test]
async fn only_a_desktop_page_of_this_machine_reaches_it() {
    let d = desktop(false, |_| {});
    for (name, value) in [
        ("sec-fetch-site", "cross-site"),
        ("x-forwarded-for", "10.0.0.1"),
        ("host", "fluffmind.example.com"),
    ] {
        let (status, _) = call_with(
            &d.app,
            Method::PUT,
            Some(json!({ "on": true })),
            &[(name, value)],
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{name}");
    }
    assert!(!d.plist().exists());

    // A server (non-loopback bind), an open instance, or no service: an unknown route.
    for tweak in [
        (|c: &mut Config| c.secure_cookie = true) as fn(&mut Config),
        |c| c.allow_open = true,
        |c| c.agent_service = None,
    ] {
        let d = desktop(false, tweak);
        for (method, body) in [
            (Method::GET, None),
            (Method::PUT, Some(json!({ "on": true }))),
        ] {
            let (status, _) = call(&d.app, method, body).await;
            assert_eq!(status, StatusCode::NOT_FOUND);
        }
        assert!(!d.plist().exists());
    }
}

/// Review of #354: Homebrew's current label (`sh.brew.fluffmind`, the owner's Mac) and its older
/// one, in the user's LaunchAgents and in /Library/LaunchDaemons (`sudo brew services`).
#[tokio::test]
async fn every_homebrew_label_and_folder_counts() {
    let d = desktop(false, |_| {});
    assert_eq!(d.paths.homebrew.len(), 4);
    for file in &d.paths.homebrew {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "<plist/>").unwrap();
        let (_, status) = call(&d.app, Method::GET, None).await;
        assert_eq!(status["managedBy"], "homebrew", "{}", file.display());
        let (code, body) = call(&d.app, Method::PUT, Some(json!({ "on": true }))).await;
        assert_eq!(
            (code, &body["reason"]),
            (StatusCode::CONFLICT, &json!("homebrew"))
        );
        std::fs::remove_file(file).unwrap();
    }
    assert!(!d.plist().exists());
}

/// Review of #354: another fluffmind on the service's address (an unknown label, a terminal
/// `serve`) is never doubled: 409 `running`, nothing registered.
#[tokio::test]
async fn another_fluffmind_on_the_address_is_never_doubled() {
    use std::io::{BufRead, BufReader};
    // Another process (this one's own server is "us": same process id on `/health`).
    let other = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(other.path().join("notes")).unwrap();
    let port = closed_port();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_fluffmind"))
        .env_clear()
        .env("HOME", other.path())
        .env("XDG_STATE_HOME", other.path().join("state"))
        .args(["serve", "--port", &port.to_string(), "--vault"])
        .arg(other.path().join("notes"))
        .arg("--data-dir")
        .arg(other.path().join("data"))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let lines = BufReader::new(child.stdout.take().unwrap()).lines();
    assert!(
        lines
            .map_while(Result::ok)
            .any(|l| l.starts_with("fluffmind listening")),
        "the other fluffmind did not start"
    );
    // The service would serve `port`, where that other one answers.
    let d = desktop_on(
        Os::MacOs,
        false,
        Arc::new(Fake::default()),
        |p| p.port = port,
        |_| {},
    );
    let (code, body) = call(&d.app, Method::PUT, Some(json!({ "on": true }))).await;
    assert_eq!(code, StatusCode::CONFLICT, "{body}");
    assert_eq!(body["reason"], "running");
    assert!(!d.plist().exists());
    assert_eq!(d.fake.ran(), Vec::<String>::new());
    let _ = child.kill();
    let _ = child.wait();
}

/// Review of #354: on Windows the state comes from the Task Scheduler, not only from the task's
/// XML record (`schtasks /Query`).
#[tokio::test]
async fn windows_asks_the_task_scheduler() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let task = Arc::new(AtomicBool::new(true));
    let hook: Hook = {
        let task = task.clone();
        Box::new(
            move |cmd: &Cmd| match cmd.args.first().map(String::as_str) {
                Some("/Query") if !task.load(Ordering::SeqCst) => Err("no such task".into()),
                _ => Ok(()),
            },
        )
    };
    let fake = Arc::new(Fake {
        ran: Mutex::default(),
        hook: Some(hook),
    });
    let d = desktop_on(
        Os::Windows,
        false,
        fake.clone(),
        |p| p.user = r"LAPTOP\ada".into(),
        |_| {},
    );
    // A task without its record: registered, broken.
    let (_, status) = call(&d.app, Method::GET, None).await;
    assert_eq!(
        (&status["on"], &status["state"]),
        (&json!(true), &json!("broken"))
    );
    assert_eq!(fake.ran(), ["schtasks /Query /TN Fluffmind Agent"]);
    // Neither: off.
    task.store(false, Ordering::SeqCst);
    let (_, status) = call(&d.app, Method::GET, None).await;
    assert_eq!(status["on"], false);
    // A record whose task is gone: broken.
    let (code, _) = call(&d.app, Method::PUT, Some(json!({ "on": true }))).await;
    assert_eq!(code, StatusCode::OK);
    let (_, status) = call(&d.app, Method::GET, None).await;
    assert_eq!(
        (&status["on"], &status["state"]),
        (&json!(true), &json!("broken"))
    );
}

/// Review of #354: while a service is registered, a window that cannot take the address (the
/// service slow or restarting) waits and tries again instead of exiting with an error.
#[tokio::test]
async fn a_window_waits_for_a_slow_service_instead_of_exiting() {
    use fluffmind_server::service::{supervise, Build, Supervise};
    // Something else holds the address, and no fluffmind answers there.
    let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = held.local_addr().unwrap().port();
    let d = desktop_on(
        Os::MacOs,
        false,
        Arc::new(Fake::default()),
        |p| p.port = port,
        |_| {},
    );
    std::fs::create_dir_all(d.plist().parent().unwrap()).unwrap();
    let mut registered = program(d.root.path());
    registered.port = port;
    std::fs::write(
        d.plist(),
        fluffmind_server::service::render(Os::MacOs, &registered),
    )
    .unwrap();
    let (service, handovers) = AgentService::new(Setup {
        os: Os::MacOs,
        paths: d.paths.clone(),
        program: registered,
        uid: 501,
        itself: false,
        runner: Arc::new(Fake::default()),
    });
    let build: Build = Box::new(|_| Box::pin(async { Err("never built".to_string()) }));
    let quit = Arc::new(tokio::sync::Notify::new());
    let window = tokio::spawn(supervise(
        Supervise {
            host: "127.0.0.1".into(),
            port,
            service: Some((service, handovers)),
            attach: false,
            quit: quit.clone(),
            poll: std::time::Duration::from_millis(50),
            grace: std::time::Duration::from_millis(100),
            ready: None,
        },
        build,
    ));
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    assert!(!window.is_finished(), "the window exited");
    quit.notify_one();
    window.await.unwrap().unwrap();
    drop(held);
}

/// The handover (ADR-034 § 5 and § 9): the window's server stops and lets its vault locks go
/// before the service starts; the real binary then serves as the service, and a second `serve`
/// on the folder is refused. Once the service is gone, the window serves again.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn the_window_hands_its_vaults_to_the_service_and_takes_them_back() {
    use fluffmind_server::config::load_entries;
    use fluffmind_server::server::router_with_handle;
    use fluffmind_server::service::{supervise, Build, Supervise};
    use fluffmind_server::writer::{holds_any, FolderLocks};
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};

    let home = tempfile::tempdir().unwrap();
    let home_path = home.path().to_path_buf();
    let vault = home.path().join("notes");
    let data = home.path().join("data");
    std::fs::create_dir_all(&vault).unwrap();
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(vault.join("index.md"), "# Index\n").unwrap();
    std::fs::write(
        data.join("fluffmind.toml"),
        format!(
            "[[vaults]]\nid = \"docs\"\npath = \"{}\"\n",
            vault.display()
        ),
    )
    .unwrap();
    // The children's state dir (`writer::state_dir`), so both sides lock in one place.
    let state = match cfg!(target_os = "macos") {
        true => home.path().join("Library/Application Support"),
        false => home.path().join("state"),
    };
    let command = {
        let home = home_path.clone();
        move || {
            let mut command = Command::new(env!("CARGO_BIN_EXE_fluffmind"));
            command
                .env_clear()
                .env("HOME", &home)
                .env("XDG_STATE_HOME", home.join("state"));
            command
        }
    };
    let free_port = || {
        std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    };
    let port = free_port();
    let mut registered = program(&home_path);
    registered.data_dir = data.clone();
    registered.port = port;

    // The OS: `restart` starts the registered program, as systemd would; it answers once the
    // child listens (it refuses at once if the window still held a vault).
    let service: Arc<Mutex<Option<Child>>> = Arc::default();
    let hook: Hook = {
        let (service, command, registered) = (service.clone(), command.clone(), registered.clone());
        Box::new(move |cmd: &Cmd| {
            if cmd.args.last().map(String::as_str) != Some("fluffmind-agent.service")
                || cmd.args[1] != "restart"
            {
                return Ok(());
            }
            assert!(!holds_any(), "the window still holds a vault folder");
            let mut child = command()
                .args(registered.args())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            let lines = BufReader::new(child.stdout.take().unwrap()).lines();
            *service.lock().unwrap() = Some(child);
            for line in lines.map_while(Result::ok) {
                if line.starts_with("fluffmind listening") {
                    return Ok(());
                }
            }
            Err("the service did not start".into())
        })
    };
    let fake = Arc::new(Fake {
        ran: Mutex::default(),
        hook: Some(hook),
    });
    let units = home.path().join("units");
    let (agent, handovers) = AgentService::new(Setup {
        os: Os::Linux,
        paths: Paths {
            ours: units.join("fluffmind-agent.service"),
            homebrew: Vec::new(),
        },
        program: registered.clone(),
        uid: 501,
        itself: false,
        runner: fake.clone(),
    });
    let url = format!("http://127.0.0.1:{port}");
    let build: Build = {
        let (data, agent, state, url) = (data.clone(), agent.clone(), state.clone(), url.clone());
        Box::new(move |_addr| {
            let config = Config {
                vaults: load_entries(&data).unwrap(),
                data_dir: Some(data.clone()),
                folder_locks: Some(FolderLocks {
                    dir: state.join("fluffmind/locks"),
                    holder: url.clone(),
                }),
                agent_service: Some(agent.clone()),
                ..Default::default()
            };
            Box::pin(async move { router_with_handle(config) })
        })
    };
    let quit = Arc::new(tokio::sync::Notify::new());
    let window = tokio::spawn(supervise(
        Supervise {
            host: "127.0.0.1".into(),
            port,
            service: Some((agent.clone(), handovers)),
            attach: false,
            quit: quit.clone(),
            poll: std::time::Duration::from_millis(100),
            grace: std::time::Duration::from_secs(2),
            ready: None,
        },
        build,
    ));
    let until = |what: &str, check: &dyn Fn() -> bool| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !check() {
            assert!(std::time::Instant::now() < deadline, "{what}");
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    };
    let answers = || std::net::TcpStream::connect(("127.0.0.1", port)).is_ok();
    // Bound first, then built: it holds the vault once built.
    until("the window serves and holds the vault", &|| {
        answers() && holds_any()
    });

    // The switch, from the window's page.
    let put = format!(
        "PUT /api/system/agent-service HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: 11\r\n\r\n{{\"on\":true}}"
    );
    let answer = {
        use std::io::{Read, Write};
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.write_all(put.as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    };
    assert!(
        answer.starts_with("HTTP/1.") && answer.contains(" 200 "),
        "{answer}"
    );
    until("the service serves", &|| {
        service
            .lock()
            .unwrap()
            .as_mut()
            .is_some_and(|c| c.try_wait().unwrap().is_none())
            && answers()
    });
    assert_eq!(
        fake.ran(),
        [
            "systemctl --user daemon-reload",
            "systemctl --user enable fluffmind-agent.service",
            "systemctl --user restart fluffmind-agent.service",
        ]
    );
    assert!(!holds_any(), "only the service holds the vault");

    // One writer: a second `serve` on the folder is refused.
    let refused = command()
        .args(["serve", "--port", &free_port().to_string(), "--data-dir"])
        .arg(&data)
        .output()
        .unwrap();
    assert!(!refused.status.success());
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(
        stderr.contains("Fluffmind is running on this vault") && stderr.contains(&url),
        "{stderr}"
    );

    // The service goes (turned off elsewhere): the window serves the vault again.
    std::fs::remove_file(units.join("fluffmind-agent.service")).unwrap();
    if let Some(mut child) = service.lock().unwrap().take() {
        child.kill().unwrap();
        child.wait().unwrap();
    }
    until("the window serves again", &|| answers() && holds_any());

    quit.notify_one();
    window.await.unwrap().unwrap();
}
