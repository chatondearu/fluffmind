//! Desktop light mode: `fluffmind` with no command serves on loopback and opens the app, like a
//! desktop app: in a native window (system WebView, ADR-027) when built with feature `window`,
//! else in the default browser. No Electron/Tauri.

use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::config::is_loopback;

/// This build has the native window (cargo feature `window`).
pub const WINDOW: bool = cfg!(feature = "window");

/// What the run asked for and where it runs.
pub struct Launch<'a> {
    /// No command (`fluffmind` alone): open by default.
    pub bare: bool,
    /// `--open`
    pub open: bool,
    /// `--no-open`
    pub no_open: bool,
    /// `FLUFFMIND_NO_OPEN` (the container image sets it)
    pub env_no_open: bool,
    /// `--browser`: the default browser even when this build has a window.
    pub browser: bool,
    /// This build has a window ([`WINDOW`]).
    pub window: bool,
    pub container: bool,
    /// A graphical session to open a browser in.
    pub display: bool,
    pub host: &'a str,
}

#[derive(Debug, PartialEq)]
pub enum Show {
    /// A native window on the app.
    Window,
    /// The default browser on the app.
    Browser,
    /// Not asked, or opted out.
    Skip,
    /// Asked, but this run must not open one: the reason, for the log.
    Refuse(&'static str),
}

impl Launch<'_> {
    pub fn show(&self) -> Show {
        if self.no_open || self.env_no_open || !(self.bare || self.open) {
            return Show::Skip;
        }
        if self.container {
            return Show::Refuse("running in a container");
        }
        if !is_loopback(self.host) {
            return Show::Refuse("the app is not on a loopback address");
        }
        if !self.display {
            return Show::Refuse("no graphical session");
        }
        // The window is the no-command run's; `serve --open` keeps the browser.
        if self.window && self.bare && !self.browser {
            Show::Window
        } else {
            Show::Browser
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Nav {
    /// The app's own page (any frame): loads in the window.
    Stay,
    /// A web or mail address.
    External,
    /// Anything else (`file:`, `data:`, custom schemes).
    Block,
}

/// What a URL the window meets is. `app` is [`app_url`] (with its trailing slash, so
/// `http://127.0.0.1:87881/` or `http://127.0.0.1:8788@evil/` never match). The window loads
/// only `Stay`; a navigation to anything else is dropped (it may come from a frame or a
/// script: only a click on a link in the page, [`LINKS_JS`], opens the browser).
pub fn route(app: &str, url: &str) -> Nav {
    let own = url.starts_with(app)
        || url == app.trim_end_matches('/')
        || url
            .strip_prefix("blob:")
            .is_some_and(|u| u.starts_with(app))
        || url == "about:blank";
    if own {
        return Nav::Stay;
    }
    let lower = url.to_ascii_lowercase();
    if ["http://", "https://", "mailto:"]
        .iter()
        .any(|scheme| lower.starts_with(scheme))
    {
        Nav::External
    } else {
        Nav::Block
    }
}

/// A new window or a download the window is asked for goes to the browser when it is a web
/// or mail address, the app's own pages included; `blob:`, `data:` and the rest are dropped.
pub fn leaves(app: &str, url: &str) -> bool {
    match route(app, url) {
        Nav::External => true,
        Nav::Stay => url.starts_with(app),
        Nav::Block => false,
    }
}

/// A download the window saves itself (into the Downloads folder): a vault's export. The
/// browser has no session of a locked app.
pub fn keeps_download(app: &str, url: &str) -> bool {
    url.strip_prefix(app.trim_end_matches('/'))
        .and_then(|path| path.strip_prefix("/api/vaults/"))
        .and_then(|path| path.strip_suffix("/export"))
        .is_some_and(|vault| !vault.is_empty() && !vault.contains(['/', '?', '#']))
}

/// Injected in the window's top frame: the clicks that leave for the browser ([`leaves`]),
/// only those the app did not take itself. Frames and scripts never open it. Tested by
/// `apps/web/app/utils/desktop-links.test.ts`.
pub const LINKS_JS: &str = include_str!("links.js");

/// NVIDIA's switch for Wayland explicit sync, which kills the window on some setups
/// ("Error 71 (Protocol error) dispatching to Wayland display").
pub const NV_EXPLICIT_SYNC_OFF: &str = "__NV_DISABLE_EXPLICIT_SYNC";

/// Whether the window must set [`NV_EXPLICIT_SYNC_OFF`]: a Wayland session with the NVIDIA
/// kernel driver, unless the user already set it (any value, empty included).
pub fn needs_explicit_sync_off(
    wayland_display: Option<&OsStr>,
    nvidia: bool,
    already: Option<&OsStr>,
) -> bool {
    already.is_none() && nvidia && wayland_display.is_some_and(|v| !v.is_empty())
}

/// Sets [`NV_EXPLICIT_SYNC_OFF`] where needed. Call it before GTK / WebKit start and before
/// any other thread does (environment writes race with reads).
pub fn apply_nvidia_wayland_workaround() {
    if needs_explicit_sync_off(
        std::env::var_os("WAYLAND_DISPLAY").as_deref(),
        // The proprietary and open NVIDIA modules; nouveau is `/sys/module/nouveau`.
        Path::new("/sys/module/nvidia").exists(),
        std::env::var_os(NV_EXPLICIT_SYNC_OFF).as_deref(),
    ) {
        std::env::set_var(NV_EXPLICIT_SYNC_OFF, "1");
    }
}

/// Starts the page's close (apps/web `utils/window-close.ts`): saves, then asks an editor that
/// cannot save. No hook (the lock page, a page not loaded yet): close.
pub const CLOSE_START_JS: &str =
    "window.__fluffmindClose ? window.__fluffmindClose.start() : 'close'";
/// Polled while the page answers `saving` or `asking`.
pub const CLOSE_STATE_JS: &str =
    "window.__fluffmindClose ? window.__fluffmindClose.state() : 'close'";
/// How often the window asks the page again.
pub const CLOSE_POLL: Duration = Duration::from_millis(100);
/// Saves that take longer than this no longer hold the window (a hung request).
pub const CLOSE_SAVE_LIMIT: Duration = Duration::from_secs(10);
/// A page that has not answered for this long (its script hung, it never loaded the hook's
/// answer) no longer holds the window: it closes without the page's saves (logged).
pub const CLOSE_SILENCE: Duration = Duration::from_secs(5);
/// macOS terminate (Dock Quit, logout, shutdown): no answer can come back, so the window
/// starts the page's saves and gives them this long before the drain.
pub const TERMINATE_FLUSH: Duration = Duration::from_secs(1);

#[derive(Debug, PartialEq)]
pub enum CloseAction {
    Nothing,
    /// Evaluate this script; its answer goes to [`CloseFlow::answer`].
    Ask(&'static str),
    /// Hide the window, drain the server, end the process.
    Exit,
}

/// The window's close, as a state machine fed by the window's events (`window.rs`), so its
/// sequence is tested without a WebView.
#[derive(Debug, Default)]
pub struct CloseFlow {
    /// When the close started; `None`: not closing.
    started: Option<Instant>,
    /// When the question still unanswered was asked (meaningless while `poll_at` is set).
    asked: Option<Instant>,
    /// When to ask the page again.
    poll_at: Option<Instant>,
}

impl CloseFlow {
    /// The window's close button, Cmd-W, Cmd-Q, Ctrl+C in the terminal.
    pub fn request(&mut self, now: Instant) -> CloseAction {
        if self.started.is_some() {
            // The page is saving or asking the user; a dead page is the silence timer's.
            return self.tick(now);
        }
        self.started = Some(now);
        self.asked = Some(now);
        CloseAction::Ask(CLOSE_START_JS)
    }

    /// The page's answer (JSON) to the last [`CloseAction::Ask`].
    pub fn answer(&mut self, answer: &str, now: Instant) -> CloseAction {
        let Some(started) = self.started else {
            return CloseAction::Nothing;
        };
        match close_step(answer, now - started) {
            CloseStep::Wait => {
                self.poll_at = Some(now + CLOSE_POLL);
                CloseAction::Nothing
            }
            // The user keeps unsaved edits: a later close asks again.
            CloseStep::Stay => {
                *self = Self::default();
                CloseAction::Nothing
            }
            CloseStep::Close => CloseAction::Exit,
        }
    }

    /// A timer the window set with [`CloseFlow::wake_at`] went off.
    pub fn tick(&mut self, now: Instant) -> CloseAction {
        if self.started.is_none() {
            return CloseAction::Nothing;
        }
        // A pending poll first: the silence is the page's, never the window's own lateness.
        if let Some(at) = self.poll_at {
            if now < at {
                return CloseAction::Nothing;
            }
            self.poll_at = None;
            self.asked = Some(now);
            return CloseAction::Ask(CLOSE_STATE_JS);
        }
        if self.asked.is_some_and(|asked| now - asked >= CLOSE_SILENCE) {
            eprintln!("The page did not answer the close: closing without its saves.");
            return CloseAction::Exit;
        }
        CloseAction::Nothing
    }

    /// When the window must call [`CloseFlow::tick`]; `None`: no timer.
    pub fn wake_at(&self) -> Option<Instant> {
        self.started?;
        self.poll_at.or(Some(self.asked? + CLOSE_SILENCE))
    }
}

/// Wakes the window's event loop at [`CloseFlow::wake_at`] with a thread: tao's GTK loop never
/// times out on `ControlFlow::WaitUntil`, it sleeps until some other event arrives.
#[derive(Debug, Default)]
pub struct WakeTimer {
    armed: Option<Instant>,
}

impl WakeTimer {
    /// The wake armed for `at` arrived, maybe before it: the next [`Self::arm`] arms it again.
    /// A stale wake (another deadline is armed) changes nothing, or threads would pile up.
    pub fn fired(&mut self, at: Instant) {
        if self.armed == Some(at) {
            self.armed = None;
        }
    }

    /// Calls `wake` with `at` once it has passed; a deadline already armed is not armed again.
    /// An earlier thread still wakes later: [`CloseFlow::tick`] ignores it.
    pub fn arm(&mut self, at: Option<Instant>, wake: impl FnOnce(Instant) + Send + 'static) {
        if at == self.armed {
            return;
        }
        self.armed = at;
        if let Some(at) = at {
            std::thread::spawn(move || {
                std::thread::sleep(at.saturating_duration_since(Instant::now()));
                wake(at);
            });
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum CloseStep {
    /// Ask the page again after [`CLOSE_POLL`].
    Wait,
    /// Close: the server drains, then the process ends.
    Close,
    /// The user keeps unsaved edits: the window stays open.
    Stay,
}

/// The window's next step on the page's answer (JSON, as the WebView serializes it) after
/// `waited` since the close started. A question to the user has no time limit; saves do.
pub fn close_step(answer: &str, waited: Duration) -> CloseStep {
    match answer.trim().trim_matches('"') {
        "stay" => CloseStep::Stay,
        "asking" => CloseStep::Wait,
        "saving" if waited < CLOSE_SAVE_LIMIT => CloseStep::Wait,
        // `close`, no hook (`null`, empty), an error, or saves past the limit.
        _ => CloseStep::Close,
    }
}

/// Runs a native window on `url` until it closes, then ends the process. `before_exit` runs
/// once the page has saved (the server's drain, when this process started one); a message on
/// `close` (Ctrl+C) closes it as its button does. The WebView keeps its data in
/// `<data dir>/webview`. Returns only when the window could not open (no WebView2 on Windows, a
/// build without feature `window`): the browser opens instead, and `close` is dropped.
pub fn open_window(
    url: &str,
    data_dir: &Path,
    before_exit: Box<dyn FnOnce()>,
    close: tokio::sync::oneshot::Receiver<()>,
) {
    #[cfg(feature = "window")]
    {
        let Err(e) = crate::window::run(url, &data_dir.join("webview"), before_exit, close);
        eprintln!("Could not open the app window: {e}. Opening the browser instead.");
    }
    #[cfg(not(feature = "window"))]
    let _ = (data_dir, before_exit, close);
    open_in_browser(url);
}

/// `FLUFFMIND_NO_OPEN`: any value opts out but an empty one or `0` (unset = open).
pub fn env_opt_out(value: Option<&str>) -> bool {
    value.is_some_and(|v| !v.is_empty() && v != "0")
}

/// Docker's and Podman's marker files.
pub fn in_container() -> bool {
    Path::new("/.dockerenv").exists() || Path::new("/run/.containerenv").exists()
}

/// Without one, `xdg-open` falls back to a text browser that would take over the terminal.
pub fn has_display() -> bool {
    if cfg!(any(target_os = "macos", windows)) {
        return true;
    }
    ["DISPLAY", "WAYLAND_DISPLAY"]
        .iter()
        .any(|var| std::env::var_os(var).is_some_and(|v| !v.is_empty()))
}

pub fn app_url(host: &str, port: u16) -> String {
    if host.contains(':') {
        format!("http://[{host}]:{port}/")
    } else {
        format!("http://{host}:{port}/")
    }
}

/// Starts the OS opener on `url` and returns at once (a browser may run long after this
/// process ends). A missing opener only logs.
pub fn open_in_browser(url: &str) {
    let mut command = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(windows) {
        // ShellExecute on the URL: the default browser.
        let mut c = Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else {
        Command::new("xdg-open")
    };
    let spawned = command
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match spawned {
        // Reaped off the async runtime; a browser left running after we exit is fine.
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(e) => eprintln!("Could not open a browser ({e}): open {url} yourself."),
    }
}

/// Whether a fluffmind answers `GET /health` on `host:port` (not just any program on the
/// port).
pub async fn is_fluffmind(host: &str, port: u16) -> bool {
    health(host, port).await.is_some()
}

/// The raw answer (head and body) of a fluffmind's `GET /health` on `host:port`, if one
/// answers. HTTP/1.0 by hand: the server answers and closes.
pub async fn health(host: &str, port: u16) -> Option<String> {
    let probe = async {
        let mut stream = tokio::net::TcpStream::connect((host, port)).await.ok()?;
        let request = format!(
            "GET /health HTTP/1.0\r\nHost: {}\r\n\r\n",
            app_url(host, port)
                .trim_start_matches("http://")
                .trim_end_matches('/')
        );
        stream.write_all(request.as_bytes()).await.ok()?;
        let mut answer = Vec::new();
        stream.take(4096).read_to_end(&mut answer).await.ok()?;
        let answer = String::from_utf8_lossy(&answer).into_owned();
        (answer.starts_with("HTTP/1.") && answer.contains(r#""app":"fluffmind""#)).then_some(answer)
    };
    tokio::time::timeout(Duration::from_secs(2), probe)
        .await
        .ok()
        .flatten()
}

/// Single instance: when a fluffmind already serves `host:port`, open it and return true
/// (the caller exits instead of failing with "address in use").
pub async fn reuse_running(host: &str, port: u16, open: impl FnOnce(&str)) -> bool {
    if !is_fluffmind(host, port).await {
        return false;
    }
    let url = app_url(host, port);
    println!("Fluffmind is already running: opening {url}");
    open(&url);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_saves_an_export_and_no_other_download() {
        let app = "http://127.0.0.1:8788/";
        assert!(keeps_download(
            app,
            "http://127.0.0.1:8788/api/vaults/notes/export"
        ));
        for url in [
            "http://127.0.0.1:8788/api/vaults/notes/import",
            "http://127.0.0.1:8788/api/attachments/a/export",
            "http://127.0.0.1:8788/api/vaults/a/b/export",
            "http://127.0.0.1:87880/api/vaults/notes/export",
            "https://example.com/api/vaults/notes/export",
        ] {
            assert!(!keeps_download(app, url), "{url}");
        }
    }

    fn launch() -> Launch<'static> {
        Launch {
            bare: true,
            open: false,
            no_open: false,
            env_no_open: false,
            browser: false,
            window: false,
            container: false,
            display: true,
            host: "127.0.0.1",
        }
    }

    fn windowed() -> Launch<'static> {
        Launch {
            window: true,
            ..launch()
        }
    }

    #[test]
    fn a_bare_run_on_loopback_opens_the_browser() {
        assert_eq!(launch().show(), Show::Browser);
        for host in ["localhost", "::1"] {
            assert_eq!(Launch { host, ..launch() }.show(), Show::Browser);
        }
    }

    #[test]
    fn a_build_with_the_window_opens_it_on_a_bare_run() {
        assert_eq!(windowed().show(), Show::Window);
        let browser = Launch {
            browser: true,
            ..windowed()
        };
        assert_eq!(
            browser.show(),
            Show::Browser,
            "--browser forces the browser"
        );
        let serve = Launch {
            bare: false,
            open: true,
            ..windowed()
        };
        assert_eq!(
            serve.show(),
            Show::Browser,
            "serve --open keeps the browser"
        );
    }

    #[test]
    fn the_window_obeys_the_same_refusals() {
        for skip in [
            Launch {
                no_open: true,
                ..windowed()
            },
            Launch {
                env_no_open: true,
                ..windowed()
            },
            Launch {
                bare: false,
                ..windowed()
            },
        ] {
            assert_eq!(skip.show(), Show::Skip);
        }
        for refuse in [
            Launch {
                container: true,
                ..windowed()
            },
            Launch {
                display: false,
                ..windowed()
            },
            Launch {
                host: "0.0.0.0",
                ..windowed()
            },
        ] {
            assert!(matches!(refuse.show(), Show::Refuse(_)));
        }
    }

    #[test]
    fn serve_opens_only_with_open() {
        let serve = Launch {
            bare: false,
            ..launch()
        };
        assert_eq!(serve.show(), Show::Skip);
        assert_eq!(
            Launch {
                open: true,
                ..serve
            }
            .show(),
            Show::Browser
        );
    }

    #[test]
    fn the_flag_and_the_env_opt_out() {
        let no_open = Launch {
            no_open: true,
            open: true,
            ..launch()
        };
        assert_eq!(no_open.show(), Show::Skip);
        let env = Launch {
            env_no_open: true,
            ..launch()
        };
        assert_eq!(env.show(), Show::Skip);
    }

    #[test]
    fn the_window_keeps_the_app_origin_and_sends_the_rest_out() {
        let app = "http://127.0.0.1:8788/";
        for url in [
            "http://127.0.0.1:8788/",
            "http://127.0.0.1:8788",
            "http://127.0.0.1:8788/v/notes/a?b=1#c",
            "http://127.0.0.1:8788/login",
            // An embedded attachment (a PDF in a frame) loads; a click on it goes out (LINKS_JS).
            "http://127.0.0.1:8788/api/attachments/notes/plan.pdf",
            // An HTML page's sandboxed frame (ADR-033) loads too.
            "http://127.0.0.1:8788/api/pages/notes/demo.html?vault=notes",
            "blob:http://127.0.0.1:8788/5f1c",
            "about:blank",
        ] {
            assert_eq!(route(app, url), Nav::Stay, "{url}");
        }
        for url in [
            "https://example.com/",
            "HTTP://example.com",
            "http://127.0.0.1:87881/",
            "http://127.0.0.1:8788@evil.example/",
            "http://localhost:8788/",
            "mailto:someone@example.com",
        ] {
            assert_eq!(route(app, url), Nav::External, "{url}");
        }
        for url in [
            "file:///etc/passwd",
            "data:text/html,hi",
            "javascript:alert(1)",
            "blob:https://evil.example/1",
            "obsidian://open",
        ] {
            assert_eq!(route(app, url), Nav::Block, "{url}");
        }
    }

    #[test]
    fn new_windows_and_downloads_open_web_addresses_outside() {
        let app = "http://127.0.0.1:8788/";
        assert!(leaves(app, "http://127.0.0.1:8788/api/attachments/a.pdf"));
        assert!(leaves(app, "https://example.com/"));
        assert!(leaves(app, "mailto:someone@example.com"));
        assert!(leaves(app, "http://127.0.0.1:8788/v/notes/a"));
        // A public page link (ADR-033, H13a) opens in the browser, never in the window.
        assert!(leaves(app, "http://127.0.0.1:8788/s/token"));
        for url in ["about:blank", "blob:http://127.0.0.1:8788/1", "file:///x"] {
            assert!(!leaves(app, url), "{url}");
        }
    }

    #[test]
    fn the_close_sequence_saves_polls_and_exits() {
        let t0 = Instant::now();
        let mut flow = CloseFlow::default();
        assert_eq!(flow.wake_at(), None, "no timer while open");
        assert_eq!(flow.tick(t0), CloseAction::Nothing);
        assert_eq!(flow.request(t0), CloseAction::Ask(CLOSE_START_JS));
        // Saving: ask again after the poll interval, not before.
        assert_eq!(flow.answer("\"saving\"", t0), CloseAction::Nothing);
        assert_eq!(flow.wake_at(), Some(t0 + CLOSE_POLL));
        assert_eq!(flow.tick(t0), CloseAction::Nothing);
        let t1 = t0 + CLOSE_POLL;
        assert_eq!(flow.tick(t1), CloseAction::Ask(CLOSE_STATE_JS));
        // A second click while the page works does not start another close.
        assert_eq!(flow.request(t1), CloseAction::Nothing);
        assert_eq!(flow.answer("\"close\"", t1), CloseAction::Exit);
    }

    #[test]
    fn stay_reopens_and_a_later_close_starts_again() {
        let t0 = Instant::now();
        let mut flow = CloseFlow::default();
        flow.request(t0);
        assert_eq!(flow.answer("\"asking\"", t0), CloseAction::Nothing);
        assert_eq!(flow.answer("\"stay\"", t0), CloseAction::Nothing);
        assert_eq!(flow.wake_at(), None);
        // A stale answer after "stay" changes nothing.
        assert_eq!(flow.answer("\"close\"", t0), CloseAction::Nothing);
        assert_eq!(flow.request(t0), CloseAction::Ask(CLOSE_START_JS));
    }

    #[test]
    fn a_page_that_never_answers_is_closed_after_the_silence() {
        let t0 = Instant::now();
        let mut flow = CloseFlow::default();
        flow.request(t0);
        assert_eq!(flow.wake_at(), Some(t0 + CLOSE_SILENCE));
        assert_eq!(flow.tick(t0 + CLOSE_SILENCE / 2), CloseAction::Nothing);
        assert_eq!(flow.request(t0 + CLOSE_SILENCE / 2), CloseAction::Nothing);
        assert_eq!(flow.tick(t0 + CLOSE_SILENCE), CloseAction::Exit);
        // A second click after the silence closes too.
        let mut flow = CloseFlow::default();
        flow.request(t0);
        assert_eq!(flow.request(t0 + CLOSE_SILENCE), CloseAction::Exit);
        // A page that keeps answering "asking" (the user deciding) is never cut short.
        let mut flow = CloseFlow::default();
        flow.request(t0);
        flow.answer("\"asking\"", t0);
        let mut t = t0;
        for _ in 0..200 {
            t += CLOSE_POLL;
            assert_eq!(flow.tick(t), CloseAction::Ask(CLOSE_STATE_JS));
            assert_eq!(flow.answer("\"asking\"", t), CloseAction::Nothing);
        }
        assert!(t - t0 > CLOSE_SILENCE * 3);
    }

    #[test]
    fn a_late_poll_is_sent_before_the_page_is_called_silent() {
        let t0 = Instant::now();
        let mut flow = CloseFlow::default();
        flow.request(t0);
        flow.answer("\"asking\"", t0);
        let late = t0 + CLOSE_SILENCE * 3;
        assert_eq!(flow.tick(late), CloseAction::Ask(CLOSE_STATE_JS));
        // The silence counts from that question.
        assert_eq!(flow.wake_at(), Some(late + CLOSE_SILENCE));
        assert_eq!(flow.tick(late + CLOSE_SILENCE), CloseAction::Exit);
    }

    #[test]
    fn the_wake_timer_fires_by_itself_once_per_deadline() {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut timer = WakeTimer::default();
        let at = Instant::now() + Duration::from_millis(20);
        for _ in 0..2 {
            let tx = tx.clone();
            timer.arm(Some(at), move |_| tx.send(Instant::now()).unwrap());
        }
        drop(tx);
        assert!(rx.recv_timeout(Duration::from_secs(5)).unwrap() >= at);
        // The second arm dropped its sender unused.
        assert!(rx.recv_timeout(Duration::from_secs(5)).is_err());
    }

    #[test]
    fn an_early_wake_arms_its_deadline_again_and_a_stale_one_does_not() {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut timer = WakeTimer::default();
        let stale = Instant::now() + Duration::from_millis(10);
        let at = stale + Duration::from_millis(10);
        let arm = |timer: &mut WakeTimer, at| {
            let tx = tx.clone();
            timer.arm(Some(at), move |woken| tx.send(woken).unwrap());
        };
        arm(&mut timer, stale);
        arm(&mut timer, at);
        // The first deadline's wake, while the second is armed: no third thread.
        timer.fired(stale);
        arm(&mut timer, at);
        // The second's own wake, taken as early: armed again.
        timer.fired(at);
        arm(&mut timer, at);
        drop(tx);
        let mut woken: Vec<_> = rx.iter().collect();
        woken.sort();
        assert_eq!(woken, [stale, at, at]);
    }

    #[test]
    fn a_close_waits_for_saves_and_answers_but_saves_have_a_limit() {
        let now = Duration::ZERO;
        let late = CLOSE_SAVE_LIMIT;
        assert_eq!(close_step("\"saving\"", now), CloseStep::Wait);
        assert_eq!(close_step("\"saving\"", late), CloseStep::Close);
        // The user deciding about unsaved edits is never cut short.
        assert_eq!(close_step("\"asking\"", late * 10), CloseStep::Wait);
        assert_eq!(close_step("\"stay\"", now), CloseStep::Stay);
        assert_eq!(close_step("\"close\"", now), CloseStep::Close);
        // No hook on the page (the lock page), or nothing the page could say.
        for answer in ["null", "", "undefined", "\"idle\""] {
            assert_eq!(close_step(answer, now), CloseStep::Close, "{answer}");
        }
    }

    #[test]
    fn the_env_opt_out_is_any_value_but_empty_or_zero() {
        for value in [None, Some(""), Some("0")] {
            assert!(!env_opt_out(value), "{value:?}");
        }
        for value in ["1", "true", "yes"] {
            assert!(env_opt_out(Some(value)), "{value}");
        }
    }

    #[test]
    fn never_off_loopback_in_a_container_or_without_a_display() {
        for host in ["0.0.0.0", "192.168.1.10", "::"] {
            assert!(matches!(
                Launch { host, ..launch() }.show(),
                Show::Refuse(_)
            ));
        }
        let container = Launch {
            container: true,
            ..launch()
        };
        assert!(matches!(container.show(), Show::Refuse(_)));
        let headless = Launch {
            display: false,
            ..launch()
        };
        assert!(matches!(headless.show(), Show::Refuse(_)));
    }

    #[test]
    fn explicit_sync_is_off_on_nvidia_wayland_unless_the_user_set_it() {
        let wayland = Some(OsStr::new("wayland-0"));
        assert!(needs_explicit_sync_off(wayland, true, None));
        for set in ["1", "0", ""] {
            assert!(
                !needs_explicit_sync_off(wayland, true, Some(OsStr::new(set))),
                "{set:?}"
            );
        }
        assert!(!needs_explicit_sync_off(wayland, false, None));
        assert!(!needs_explicit_sync_off(None, true, None));
        assert!(!needs_explicit_sync_off(Some(OsStr::new("")), true, None));
    }

    #[test]
    fn app_url_brackets_ipv6() {
        assert_eq!(app_url("127.0.0.1", 8788), "http://127.0.0.1:8788/");
        assert_eq!(app_url("::1", 9000), "http://[::1]:9000/");
    }
}
