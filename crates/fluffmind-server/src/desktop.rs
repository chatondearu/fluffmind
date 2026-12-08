//! Desktop light mode: `fluffmind` with no command serves on loopback and opens the app, like a
//! desktop app: in a native window (system WebView, ADR-027) when built with feature `window`,
//! else in the default browser. No Electron/Tauri.

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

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

/// Injected in the window's top frame (ADR-027): a click on a link off the app, or to a file
/// its API serves (`/api/…`: the window has no back button), goes through `window.open`, which
/// the window hands to the browser ([`leaves`]). Frames and scripts never open it.
pub const LINKS_JS: &str = r#"if (window.top === window) document.addEventListener('click', (e) => {
  const a = e.target instanceof Element && e.target.closest('a[href]')
  if (!a || e.button !== 0) return
  const u = new URL(a.href, location.href)
  if (u.origin === location.origin && !u.pathname.startsWith('/api/')) return
  e.preventDefault()
  window.open(u.href, '_blank')
}, true)"#;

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
/// once the page has saved (the server's drain, when this process started one). The WebView
/// keeps its data in `<data dir>/webview`. Returns only when the window could not open (no
/// WebView2 on Windows, a build without feature `window`): the browser opens instead.
pub fn open_window(url: &str, data_dir: &Path, before_exit: Box<dyn FnOnce()>) {
    #[cfg(feature = "window")]
    {
        let Err(e) = crate::window::run(url, &data_dir.join("webview"), before_exit);
        eprintln!("Could not open the app window: {e}. Opening the browser instead.");
    }
    #[cfg(not(feature = "window"))]
    let _ = (data_dir, before_exit);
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
/// port). HTTP/1.0 by hand: the server answers and closes.
pub async fn is_fluffmind(host: &str, port: u16) -> bool {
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
        let answer = String::from_utf8_lossy(&answer);
        Some(answer.starts_with("HTTP/1.") && answer.contains(r#""app":"fluffmind""#))
    };
    tokio::time::timeout(Duration::from_secs(2), probe)
        .await
        .ok()
        .flatten()
        .unwrap_or(false)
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
        for url in ["about:blank", "blob:http://127.0.0.1:8788/1", "file:///x"] {
            assert!(!leaves(app, url), "{url}");
        }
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
    fn app_url_brackets_ipv6() {
        assert_eq!(app_url("127.0.0.1", 8788), "http://127.0.0.1:8788/");
        assert_eq!(app_url("::1", 9000), "http://[::1]:9000/");
    }
}
