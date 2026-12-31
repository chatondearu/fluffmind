//! The Fluffmind server inside the Android app's process: `Native.start` serves the SPA and its
//! API on loopback, and answers the address and a session cookie for the app's WebView.
//!
//! Any app on the phone can reach 127.0.0.1, so the instance is always locked: only the cookie
//! handed over JNI opens it.

mod logs;

use std::net::{Ipv4Addr, SocketAddr, TcpListener};
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use fluffmind_server::auth::{Lock, Secret, Store};
use fluffmind_server::config::{ensure_default_modules, ensure_default_vault, load_entries};
use fluffmind_server::server::{router_with_handle, Config, Handle};
use fluffmind_server::snapshot::DEFAULT_IDLE;
use jni::objects::{JObject, JString};
use jni::EnvUnowned;
use tokio::runtime::Runtime;

/// Kept from one start to the next: the page's origin holds its local storage.
const PORT: u16 = 8788;

/// The server of this process, for its whole life.
struct Running {
    url: String,
    store: Store,
    handle: Handle,
    runtime: Runtime,
}

static SERVER: Mutex<Option<Running>> = Mutex::new(None);

/// What the WebView needs: where to go, and the cookie that opens it.
#[derive(Debug)]
pub struct Session {
    pub url: String,
    pub cookie: String,
}

/// Starts the server on the first call; each call answers a fresh session. `files` is the
/// app's private folder: `fluffmind/` is the data dir, `vaults/notes/` the first vault.
pub fn start(files: &Path) -> Result<Session, String> {
    let mut server = SERVER.lock().unwrap_or_else(PoisonError::into_inner);
    if server.is_none() {
        *server = Some(serve(files, PORT)?);
    }
    let running = server.as_ref().expect("just started");
    // Whatever session was left (an earlier process, a signed-out page) ends here.
    running.store.revoke_all()?;
    let token = running.store.create_session(None)?;
    Ok(Session {
        url: running.url.clone(),
        cookie: format!("fm_session={token}; Path=/; HttpOnly; SameSite=Strict"),
    })
}

/// The app came to the foreground: every sync target runs, without waiting for it.
pub fn foreground() {
    if let Some((handle, runtime)) = running() {
        runtime.spawn(async move { handle.sync_all().await });
    }
}

/// The app is being left: every sync target runs, and this blocks until they ended.
pub fn leave() {
    if let Some((handle, runtime)) = running() {
        runtime.block_on(handle.sync_all());
        println!("fluffmind: leave: sync runs ended");
    }
}

/// The server's handles, taken out of the lock: nothing waits on a run while holding it.
fn running() -> Option<(Handle, tokio::runtime::Handle)> {
    let server = SERVER.lock().unwrap_or_else(PoisonError::into_inner);
    server
        .as_ref()
        .map(|r| (r.handle.clone(), r.runtime.handle().clone()))
}

fn serve(files: &Path, port: u16) -> Result<Running, String> {
    let data = files.join("fluffmind");
    ensure_default_vault(&data, Some(&files.join("vaults/notes")))?;
    ensure_default_modules(&data)?;
    let runtime = Runtime::new().map_err(|e| e.to_string())?;
    // Another app may hold the port: any free one then (the page's local storage starts over).
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .or_else(|_| TcpListener::bind((Ipv4Addr::LOCALHOST, 0)))
        .map_err(|e| format!("Cannot listen on 127.0.0.1: {e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let config = Config {
        vaults: load_entries(&data)?,
        // A lock no secret opens: no hash here, and none in fluffmind.toml, so every login is
        // refused. Sessions come from `start` only.
        lock: Some(Lock {
            secret: Secret::Password,
            hash: String::new(),
            pin_length: None,
        }),
        // Android has no `git`: snapshots answer `unavailable`.
        git: None,
        snapshot_idle: DEFAULT_IDLE,
        data_dir: Some(data.clone()),
        editable_vaults: true,
        android: true,
        // Targets run while the app's process lives, and on `foreground` / `leave`.
        sync_scheduler: true,
        ..Config::default()
    };
    // The server spawns its watchers and timers while it is built.
    let (app, handle) = {
        let _context = runtime.enter();
        router_with_handle(config)?
    };
    let store = Store::open(&data)?;
    runtime.spawn(async move {
        let app = app.into_make_service_with_connect_info::<SocketAddr>();
        match tokio::net::TcpListener::from_std(listener) {
            Ok(listener) => {
                let _ = axum::serve(listener, app).await;
            }
            Err(e) => eprintln!("fluffmind: not serving: {e}"),
        }
    });
    println!("fluffmind: serving on {addr}");
    Ok(Running {
        url: format!("http://{addr}/"),
        store,
        handle,
        runtime,
    })
}

/// `Native.start(context, filesDir)`: `"<url>\n<cookie>"`, or a `RuntimeException` with the
/// reason. `context` is the application's: certificates are checked by Android.
#[no_mangle]
pub extern "system" fn Java_io_github_chatondearu_fluffmind_Native_start<'a>(
    mut env: EnvUnowned<'a>,
    _this: JObject<'a>,
    context: JObject<'a>,
    files: JString<'a>,
) -> JString<'a> {
    #[cfg(target_os = "android")]
    logs::to_logcat();
    env.with_env(|env| -> Result<JString<'a>, StartError> {
        // Before any HTTPS client exists; later calls do nothing.
        #[cfg(target_os = "android")]
        rustls_platform_verifier::android::init_with_env(env, context)?;
        #[cfg(not(target_os = "android"))]
        let _ = context;
        let files = files.try_to_string(env)?;
        // The reason is shown, logged and can be copied: never with a secret in it.
        let session = start(Path::new(&files)).map_err(|e| {
            let e = logs::redact(&e);
            eprintln!("fluffmind: could not start: {e}");
            StartError(e)
        })?;
        Ok(env.new_string(format!("{}\n{}", session.url, session.cookie))?)
    })
    .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

/// `Native.foreground()`; does nothing before `Native.start`.
#[no_mangle]
pub extern "system" fn Java_io_github_chatondearu_fluffmind_Native_foreground<'a>(
    _env: EnvUnowned<'a>,
    _this: JObject<'a>,
) {
    foreground();
}

/// `Native.leave()`: blocking; does nothing before `Native.start`.
#[no_mangle]
pub extern "system" fn Java_io_github_chatondearu_fluffmind_Native_leave<'a>(
    _env: EnvUnowned<'a>,
    _this: JObject<'a>,
) {
    leave();
}

/// Why `Native.start` failed: the exception's message.
#[derive(Debug)]
struct StartError(String);

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StartError {}

impl From<jni::errors::Error> for StartError {
    fn from(e: jni::errors::Error) -> Self {
        Self(e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpStream;

    use super::*;

    fn call(session: &Session, cookie: bool, method: &str, path: &str, body: &str) -> String {
        let host = session.url["http://".len()..].trim_end_matches('/');
        let mut stream = TcpStream::connect(host).unwrap();
        let cookie = match cookie {
            true => format!("Cookie: {}\r\n", session.cookie.split(';').next().unwrap()),
            false => String::new(),
        };
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n{cookie}\
             Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    #[test]
    fn a_note_is_saved_with_the_session_and_nothing_opens_without_it() {
        let files = tempfile::tempdir().unwrap();
        let first = start(files.path()).unwrap();
        let ok = |answer: String| assert!(answer.starts_with("HTTP/1.1 2"), "{answer}");
        let refused = |answer: String| assert!(answer.starts_with("HTTP/1.1 401"), "{answer}");

        let note = r##"{"id":"hello","content":"# Hello\n\nfrom the phone\n"}"##;
        refused(call(&first, false, "POST", "/api/notes", note));
        ok(call(&first, true, "POST", "/api/notes", note));
        let file = files.path().join("vaults/notes/hello.md");
        assert!(std::fs::read_to_string(file)
            .unwrap()
            .contains("from the phone"));
        let read = call(&first, true, "GET", "/api/notes/hello", "");
        assert!(read.contains("from the phone"), "{read}");

        // No secret opens it, the empty hash included.
        let login = call(&first, false, "POST", "/login", r#"{"secret":"password"}"#);
        assert!(!login.starts_with("HTTP/1.1 2"), "{login}");

        // The page learns it is on a phone (card android-7). Of what it hides for that reason,
        // the CLI and the agent service do not exist here, and the lock cannot be changed: it
        // is the app's, stored in no `fluffmind.toml`.
        let session = call(&first, true, "GET", "/api/session", "");
        assert!(session.contains(r#""android":true"#), "{session}");
        for path in ["/api/system/cli-path", "/api/system/agent-service"] {
            let answer = call(&first, true, "GET", path, "");
            assert!(answer.starts_with("HTTP/1.1 404"), "{path}: {answer}");
        }
        let lock = r#"{"mode":"password","secret":"password1","current":"password1"}"#;
        let answer = call(&first, true, "PUT", "/api/lock", lock);
        assert!(answer.starts_with("HTTP/1.1 503"), "{answer}");

        // The next start of the page: same server, a new session, the old one gone.
        let second = start(files.path()).unwrap();
        assert_eq!(first.url, second.url);
        ok(call(&second, true, "GET", "/api/notes", ""));
        refused(call(&first, true, "GET", "/api/notes", ""));

        // With no target both return at once; neither touches the session.
        foreground();
        leave();
        ok(call(&second, true, "GET", "/api/notes", ""));
    }
}
