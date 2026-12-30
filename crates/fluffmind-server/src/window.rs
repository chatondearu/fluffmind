//! The native window of desktop mode (feature `window`, ADR-027): a system WebView (WKWebView,
//! WebView2, WebKitGTK) on the loopback app, the pattern of neomind's console window. It loads
//! the app's origin only; a click on a link off the app, a new window or a download goes to the
//! default browser (or mail app); anything else is dropped. Closing it asks the page to save
//! first (`desktop::close_step`), as a browser's `beforeunload` would.

use std::convert::Infallible;
use std::path::Path;
use std::time::Instant;

use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::WindowBuilder;
use wry::{NewWindowResponse, PageLoadEvent, WebContext, WebView, WebViewBuilder};

use crate::desktop::{
    keeps_download, leaves, open_in_browser, route, CloseAction, CloseFlow, Nav, WakeTimer,
    CLOSE_START_JS, LINKS_JS, TERMINATE_FLUSH,
};

enum UserEvent {
    /// The page's answer to a close question (JSON).
    Answer(String),
    /// Quit from the menu (Cmd-Q) or Ctrl+C in the terminal: a close like the window's button.
    Quit,
    /// A close deadline passed ([`WakeTimer`]).
    Tick(Instant),
}

/// Runs the window on `url` (the app's [`crate::desktop::app_url`]) on this thread, which
/// must be the main one (macOS). A close lets the page save ([`CloseFlow`]), then runs
/// `before_exit` and ends the process; a message on `close` is a close too. Only a window that
/// cannot open returns. The WebView keeps its data (WebView2's profile on Windows) in
/// `data_dir`, never next to the executable.
pub fn run(
    url: &str,
    data_dir: &Path,
    before_exit: Box<dyn FnOnce()>,
    close: tokio::sync::oneshot::Receiver<()>,
) -> Result<Infallible, String> {
    // Changed only on Linux and the BSDs (below).
    #[allow(unused_mut)]
    let mut loop_builder = EventLoopBuilder::<UserEvent>::with_user_event();
    #[cfg(any(
        target_os = "linux",
        target_os = "dragonfly",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd"
    ))]
    {
        use tao::platform::unix::EventLoopBuilderExtUnix;
        // A GApplication id needs a dot (`g_application_id_is_valid`); the macOS bundle id. On
        // Wayland it is the window's app id, matched to `<id>.desktop` (package-portable.mjs).
        loop_builder.with_app_id("io.github.chatondearu.fluffmind");
    }
    let event_loop = build_loop(loop_builder)?;
    let proxy = event_loop.create_proxy();
    // A missing menu only costs shortcuts; keep the window.
    #[cfg(target_os = "macos")]
    let _menu = macos_menu(proxy.clone())
        .map_err(|e| eprintln!("menu bar: {e}"))
        .ok();
    let window = WindowBuilder::new()
        .with_title("FluffMind")
        .with_inner_size(LogicalSize::new(1280.0, 800.0))
        .with_min_inner_size(LogicalSize::new(360.0, 480.0))
        .build(&event_loop)
        .map_err(|e| format!("window: {e}"))?;

    let mut context = WebContext::new(Some(data_dir.to_path_buf()));
    let nav_app = url.to_string();
    let new_window_app = url.to_string();
    let download_app = url.to_string();
    let wv = WebViewBuilder::new_with_web_context(&mut context)
        .with_url(url)
        // Release builds have no devtools anyway (wry's `devtools` feature is off).
        .with_devtools(cfg!(debug_assertions))
        .with_initialization_script(LINKS_JS)
        // Any frame, any script: only the app loads; nothing opens the browser from here.
        .with_navigation_handler(move |url| route(&nav_app, &url) == Nav::Stay)
        // `target="_blank"`, `window.open` (LINKS_JS): never a second WebView.
        .with_new_window_req_handler(move |url, _| {
            if leaves(&new_window_app, &url) {
                open_in_browser(&url);
            }
            NewWindowResponse::Deny
        })
        // Says the web process runs the page: `scripts/window-smoke.mjs` waits for it (a close
        // asked before then gets no answer from WebKitGTK).
        .with_on_page_load_handler(|event, _| {
            if matches!(event, PageLoadEvent::Finished) {
                eprintln!("app window: page loaded");
            }
        })
        // A file the WebView would save: the browser opens it instead, but a vault's export.
        .with_download_started_handler(move |url, _| {
            if keeps_download(&download_app, &url) {
                return true;
            }
            if leaves(&download_app, &url) {
                open_in_browser(&url);
            }
            false
        });
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    let webview = wv.build(&window).map_err(|e| format!("WebView: {e}"))?;
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let vbox = window
            .default_vbox()
            .ok_or_else(|| "gtk box missing".to_string())?;
        wv.build_gtk(vbox).map_err(|e| format!("WebView: {e}"))?
    };

    // Ctrl+C (main.rs): off the event loop, which this thread runs.
    let ctrl_c = proxy.clone();
    std::thread::spawn(move || {
        if close.blocking_recv().is_ok() {
            let _ = ctrl_c.send_event(UserEvent::Quit);
        }
    });

    let mut flow = CloseFlow::default();
    let mut timer = WakeTimer::default();
    let mut before_exit = Some(before_exit);
    event_loop.run(move |event, _, control_flow| {
        // Kept for the WebView's life (wry: dropping it loses the data directory on Windows).
        let _ = &context;
        let now = Instant::now();
        let action = match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            }
            | Event::UserEvent(UserEvent::Quit) => flow.request(now),
            Event::UserEvent(UserEvent::Answer(answer)) => flow.answer(&answer, now),
            Event::UserEvent(UserEvent::Tick(at)) => {
                timer.fired(at);
                flow.tick(now)
            }
            // macOS terminate (Dock Quit, logout, shutdown) skips the close above: start the
            // page's saves blind, give them TERMINATE_FLUSH, then drain. No question can be asked.
            Event::LoopDestroyed => {
                if let Some(before_exit) = before_exit.take() {
                    let _ = webview.evaluate_script(CLOSE_START_JS);
                    std::thread::sleep(TERMINATE_FLUSH);
                    before_exit();
                }
                CloseAction::Nothing
            }
            _ => CloseAction::Nothing,
        };
        match action {
            CloseAction::Ask(js) => ask(&webview, js, &proxy),
            CloseAction::Exit => {
                window.set_visible(false);
                if let Some(before_exit) = before_exit.take() {
                    before_exit();
                }
                *control_flow = ControlFlow::Exit;
                return;
            }
            CloseAction::Nothing => {}
        }
        *control_flow = ControlFlow::Wait;
        let tick = proxy.clone();
        timer.arm(flow.wake_at(), move |at| {
            let _ = tick.send_event(UserEvent::Tick(at));
        });
    })
}

/// tao panics when GTK cannot start (a display it cannot open, a broken session): an error
/// instead (its panic message, logged above, says why), so the caller opens the browser.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn build_loop(
    mut builder: EventLoopBuilder<UserEvent>,
) -> Result<tao::event_loop::EventLoop<UserEvent>, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| builder.build()))
        .map_err(|_| "GTK could not start".to_string())
}

#[cfg(any(target_os = "windows", target_os = "macos"))]
fn build_loop(
    mut builder: EventLoopBuilder<UserEvent>,
) -> Result<tao::event_loop::EventLoop<UserEvent>, String> {
    Ok(builder.build())
}

/// Evaluates `js` in the page; its answer comes back as a [`UserEvent::Answer`] (an empty
/// one when the page cannot be asked: the window closes). A page that never answers is
/// [`crate::desktop::CLOSE_SILENCE`]'s.
fn ask(webview: &WebView, js: &str, proxy: &EventLoopProxy<UserEvent>) {
    let answer = proxy.clone();
    if webview
        .evaluate_script_with_callback(js, move |json| {
            let _ = answer.send_event(UserEvent::Answer(json));
        })
        .is_err()
    {
        let _ = proxy.send_event(UserEvent::Answer(String::new()));
    }
}

/// App menu (Quit through the page's close, not NSApp's terminate) and Edit menu: WKWebView
/// routes Cmd-C/V/X/A/Z through it.
#[cfg(target_os = "macos")]
fn macos_menu(proxy: EventLoopProxy<UserEvent>) -> Result<muda::Menu, String> {
    use muda::accelerator::{Accelerator, Code, Modifiers};
    use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem as P, Submenu};
    let quit = MenuItem::with_id(
        "quit",
        "Quit FluffMind",
        true,
        Some(Accelerator::new(Modifiers::META, Code::KeyQ)),
    );
    let proxy = std::sync::Mutex::new(proxy);
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        if event.id.0 == "quit" {
            if let Ok(proxy) = proxy.lock() {
                let _ = proxy.send_event(UserEvent::Quit);
            }
        }
    }));
    let app = Submenu::with_items(
        "FluffMind",
        true,
        &[
            &P::about(None, None),
            &P::separator(),
            &P::hide(None),
            &P::hide_others(None),
            &P::show_all(None),
            &P::separator(),
            &quit,
        ],
    )
    .map_err(|e| e.to_string())?;
    let edit = Submenu::with_items(
        "Edit",
        true,
        &[
            &P::undo(None),
            &P::redo(None),
            &P::separator(),
            &P::cut(None),
            &P::copy(None),
            &P::paste(None),
            &P::select_all(None),
        ],
    )
    .map_err(|e| e.to_string())?;
    let window = Submenu::with_items(
        "Window",
        true,
        &[
            &P::minimize(None),
            &P::fullscreen(None),
            &P::close_window(None),
        ],
    )
    .map_err(|e| e.to_string())?;
    let menu = Menu::with_items(&[&app, &edit, &window]).map_err(|e| e.to_string())?;
    menu.init_for_nsapp();
    window.set_as_windows_menu_for_nsapp();
    Ok(menu)
}
