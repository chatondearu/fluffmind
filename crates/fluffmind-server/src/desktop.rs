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
    /// The app's own page: stays in the window.
    Stay,
    /// A web or mail link, or a file the app's API serves (an attachment): the default
    /// browser (or mail app) opens it.
    External,
    /// Anything else (`file:`, `data:`, custom schemes): nowhere.
    Block,
}

/// Where a URL the window is asked to load goes. `app` is [`app_url`] (with its trailing
/// slash, so `http://127.0.0.1:87881/` or `http://127.0.0.1:8788@evil/` never match).
pub fn route(app: &str, url: &str) -> Nav {
    // The window has no back button: a PDF or image from /api/ would replace the app.
    if let Some(path) = url.strip_prefix(app) {
        return if path.starts_with("api/") {
            Nav::External
        } else {
            Nav::Stay
        };
    }
    let own = url == app.trim_end_matches('/')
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

/// Runs a native window on `url` until it closes, then ends the process (the server with it,
/// when this process started one). Returns only when the window could not open (no WebView2
/// on Windows, a build without feature `window`): the browser opens instead.
pub fn open_window(url: &str) {
    #[cfg(feature = "window")]
    {
        let Err(e) = crate::window::run(url);
        eprintln!("Could not open a window ({e}): opening the browser.");
    }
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
            "blob:http://127.0.0.1:8788/5f1c",
            "about:blank",
        ] {
            assert_eq!(route(app, url), Nav::Stay, "{url}");
        }
        for url in [
            "http://127.0.0.1:8788/api/attachments/notes/plan.pdf",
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
