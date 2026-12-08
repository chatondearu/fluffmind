//! The native window of desktop mode (feature `window`, ADR-027): a system WebView (WKWebView,
//! WebView2, WebKitGTK) on the loopback app, the pattern of neomind's console window. It shows
//! the app's origin only: web and mail links, new windows and downloads go to the default
//! browser (or mail app), anything else is dropped.

use std::convert::Infallible;

use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::{NewWindowResponse, WebViewBuilder};

use crate::desktop::{leaves, open_in_browser, route, Nav};

/// Runs the window on `url` (the app's [`crate::desktop::app_url`]) on this thread, which
/// must be the main one (macOS). Closing it ends the process; only a window that cannot
/// open returns.
pub fn run(url: &str) -> Result<Infallible, String> {
    let mut loop_builder = EventLoopBuilder::new();
    #[cfg(any(
        target_os = "linux",
        target_os = "dragonfly",
        target_os = "freebsd",
        target_os = "netbsd",
        target_os = "openbsd"
    ))]
    {
        use tao::platform::unix::EventLoopBuilderExtUnix;
        loop_builder.with_app_id("fluffmind");
    }
    let event_loop = loop_builder.build();
    // A missing menu only costs shortcuts; keep the window.
    #[cfg(target_os = "macos")]
    let _menu = macos_menu().map_err(|e| eprintln!("menu bar: {e}")).ok();
    let window = WindowBuilder::new()
        .with_title("FluffMind")
        .with_inner_size(LogicalSize::new(1280.0, 800.0))
        .with_min_inner_size(LogicalSize::new(360.0, 480.0))
        .build(&event_loop)
        .map_err(|e| e.to_string())?;

    let app = url.to_string();
    let nav_app = app.clone();
    let new_window_app = app.clone();
    let download_app = app.clone();
    let wv = WebViewBuilder::new()
        .with_url(url)
        // Release builds have no devtools anyway (wry's `devtools` feature is off).
        .with_devtools(cfg!(debug_assertions))
        .with_navigation_handler(move |url| match route(&nav_app, &url) {
            Nav::Stay => true,
            Nav::External => {
                open_in_browser(&url);
                false
            }
            Nav::Block => false,
        })
        // `target="_blank"`, `window.open`: never a second WebView.
        .with_new_window_req_handler(move |url, _| {
            if leaves(&new_window_app, &url) {
                open_in_browser(&url);
            }
            NewWindowResponse::Deny
        })
        // An attachment or a PDF the WebView would save: the browser opens it instead.
        .with_download_started_handler(move |url, _| {
            if leaves(&download_app, &url) {
                open_in_browser(&url);
            }
            false
        });
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    let _webview = wv.build(&window).map_err(|e| e.to_string())?;
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let _webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let vbox = window
            .default_vbox()
            .ok_or_else(|| "gtk box missing".to_string())?;
        wv.build_gtk(vbox).map_err(|e| e.to_string())?
    };
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *control_flow = ControlFlow::Exit;
        }
    })
}

/// App menu (Quit) and Edit menu: WKWebView routes Cmd-C/V/X/A/Z through it.
#[cfg(target_os = "macos")]
fn macos_menu() -> Result<muda::Menu, String> {
    use muda::{Menu, PredefinedMenuItem as P, Submenu};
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
            &P::quit(None),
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
