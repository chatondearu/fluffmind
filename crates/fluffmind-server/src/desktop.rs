//! Desktop light mode: `fluffmind` with no command serves on loopback and opens the default
//! browser on the app, like a desktop app, with no shell around it (no Electron/Tauri).

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::config::is_loopback;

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
    pub container: bool,
    /// A graphical session to open a browser in.
    pub display: bool,
    pub host: &'a str,
}

#[derive(Debug, PartialEq)]
pub enum Browser {
    Open,
    /// Not asked, or opted out.
    Skip,
    /// Asked, but this run must not open one: the reason, for the log.
    Refuse(&'static str),
}

impl Launch<'_> {
    pub fn browser(&self) -> Browser {
        if self.no_open || self.env_no_open || !(self.bare || self.open) {
            return Browser::Skip;
        }
        if self.container {
            return Browser::Refuse("running in a container");
        }
        if !is_loopback(self.host) {
            return Browser::Refuse("the app is not on a loopback address");
        }
        if !self.display {
            return Browser::Refuse("no graphical session");
        }
        Browser::Open
    }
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
            container: false,
            display: true,
            host: "127.0.0.1",
        }
    }

    #[test]
    fn a_bare_run_on_loopback_opens_the_browser() {
        assert_eq!(launch().browser(), Browser::Open);
        for host in ["localhost", "::1"] {
            assert_eq!(Launch { host, ..launch() }.browser(), Browser::Open);
        }
    }

    #[test]
    fn serve_opens_only_with_open() {
        let serve = Launch {
            bare: false,
            ..launch()
        };
        assert_eq!(serve.browser(), Browser::Skip);
        assert_eq!(
            Launch {
                open: true,
                ..serve
            }
            .browser(),
            Browser::Open
        );
    }

    #[test]
    fn the_flag_and_the_env_opt_out() {
        let no_open = Launch {
            no_open: true,
            open: true,
            ..launch()
        };
        assert_eq!(no_open.browser(), Browser::Skip);
        let env = Launch {
            env_no_open: true,
            ..launch()
        };
        assert_eq!(env.browser(), Browser::Skip);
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
                Launch { host, ..launch() }.browser(),
                Browser::Refuse(_)
            ));
        }
        let container = Launch {
            container: true,
            ..launch()
        };
        assert!(matches!(container.browser(), Browser::Refuse(_)));
        let headless = Launch {
            display: false,
            ..launch()
        };
        assert!(matches!(headless.browser(), Browser::Refuse(_)));
    }

    #[test]
    fn app_url_brackets_ipv6() {
        assert_eq!(app_url("127.0.0.1", 8788), "http://127.0.0.1:8788/");
        assert_eq!(app_url("::1", 9000), "http://[::1]:9000/");
    }
}
