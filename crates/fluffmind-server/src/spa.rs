//! The UI (PLAN-043 R4a): the Nuxt SPA built by `pnpm --filter @fluffmind/web run generate`,
//! embedded in release builds (debug builds read the folder from disk), with the SPA shell
//! as the fallback for client-side routes.

use std::borrow::Cow;
use std::path::Path;

use axum::http::{header, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use rust_embed::RustEmbed;

/// Missing folder = UI not built yet: the binary still serves the API.
#[derive(RustEmbed)]
#[folder = "../../apps/web/.output/public"]
#[allow_missing = true]
struct Embedded;

/// Nuxt's SPA fallback page, then the root page.
const SHELLS: [&str; 2] = ["200.html", "index.html"];

async fn file(dir: Option<&Path>, path: &str) -> Option<Cow<'static, [u8]>> {
    match dir {
        Some(dir) => tokio::fs::read(dir.join(path)).await.ok().map(Cow::Owned),
        None => Embedded::get(path).map(|file| file.data),
    }
}

/// Plain relative segments only: nothing can name a file outside the build.
fn is_safe(path: &str) -> bool {
    !path.is_empty()
        && path
            .split('/')
            .all(|s| !s.is_empty() && s != "." && s != ".." && !s.contains(['\\', '%', '\0']))
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit_once('.').map(|(_, ext)| ext) {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("webmanifest") => "application/manifest+json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("ico") => "image/x-icon",
        Some("webp") => "image/webp",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("wasm") => "application/wasm",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Cookies ignore the port (card android-12): under this policy what the page loads from
/// another origin, another loopback port included, carries none, redirects followed. On every
/// document the app frames too, else the browser refuses the frame. WebKit ignores it.
pub(crate) const EMBEDDER_POLICY: (HeaderName, &str) = (
    HeaderName::from_static("cross-origin-embedder-policy"),
    "credentialless",
);

/// The shell frames only the app's own files.
const SHELL_CSP: &str = "frame-src 'self'; object-src 'none'";

/// WebKit ignores [`EMBEDDER_POLICY`], so there images and media of another origin load over
/// https only: an http one could be, or redirect to, another loopback port.
const WEBKIT_CSP: &str = "frame-src 'self'; object-src 'none'; img-src 'self' data: blob: https:; media-src 'self' data: blob: https:";

/// Safari, WKWebView and WebKitGTK. Chromium (WebView2 and Android's included) also says
/// `AppleWebKit`, with `Chrome/`.
fn is_webkit(user_agent: &str) -> bool {
    user_agent.contains("AppleWebKit") && !user_agent.contains("Chrome/")
}

fn shell_csp(user_agent: &str) -> HeaderValue {
    HeaderValue::from_static(if is_webkit(user_agent) {
        WEBKIT_CSP
    } else {
        SHELL_CSP
    })
}

/// A file of the build, or the SPA shell for any other path. `dir` replaces the embedded
/// build (tests). `user_agent` picks the shell's content security policy.
pub async fn serve(dir: Option<&Path>, path: &str, user_agent: &str) -> Response {
    let path = path.trim_start_matches('/');
    // Source maps would publish the app's source; never served, even if a build emits them.
    if path.ends_with(".map") {
        return StatusCode::NOT_FOUND.into_response();
    }
    if is_safe(path) {
        if let Some(data) = file(dir, path).await {
            // Nuxt hashes everything under `_nuxt/`.
            let cache = if path.starts_with("_nuxt/") {
                "public, max-age=31536000, immutable"
            } else {
                "no-cache"
            };
            let mut response = (
                [
                    (header::CONTENT_TYPE, content_type(path)),
                    (header::CACHE_CONTROL, cache),
                    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                    EMBEDDER_POLICY,
                ],
                data,
            )
                .into_response();
            if SHELLS.contains(&path) {
                let headers = response.headers_mut();
                headers.insert(header::CONTENT_SECURITY_POLICY, shell_csp(user_agent));
                headers.insert(header::VARY, HeaderValue::from_static("User-Agent"));
            }
            return response;
        }
    }
    // A missing script must not come back as HTML.
    if path.starts_with("_nuxt/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    for shell in SHELLS {
        if let Some(data) = file(dir, shell).await {
            return (
                [
                    (header::CONTENT_TYPE, content_type(shell)),
                    (header::CACHE_CONTROL, "no-cache"),
                    // A note's address never leaves for a remote image or link (ADR-026).
                    (header::REFERRER_POLICY, "same-origin"),
                    EMBEDDER_POLICY,
                ],
                [
                    (header::CONTENT_SECURITY_POLICY, shell_csp(user_agent)),
                    (header::VARY, HeaderValue::from_static("User-Agent")),
                ],
                data,
            )
                .into_response();
        }
    }
    (
        StatusCode::NOT_FOUND,
        "The UI is not built: run `pnpm --filter @fluffmind/web run generate`, then rebuild fluffmind.\n",
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webkit_alone_loads_images_over_https_only() {
        let webkit = [
            // Safari and the macOS window (WKWebView), the Linux window (WebKitGTK), iOS Chrome.
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15",
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)",
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/60.5 Safari/605.1.15",
            "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) CriOS/130.0 Mobile/15E148 Safari/604.1",
        ];
        let others = [
            // Chromium, the Android WebView, WebView2, Firefox, a script.
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36",
            "Mozilla/5.0 (Linux; Android 15; Pixel 8; wv) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/140.0 Mobile Safari/537.36",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36 Edg/140.0",
            "Mozilla/5.0 (X11; Linux x86_64; rv:142.0) Gecko/20100101 Firefox/142.0",
            "",
        ];
        for agent in webkit {
            assert_eq!(shell_csp(agent), WEBKIT_CSP, "{agent}");
        }
        for agent in others {
            assert_eq!(shell_csp(agent), SHELL_CSP, "{agent}");
        }
    }

    #[test]
    fn only_plain_relative_paths_are_looked_up() {
        assert!(is_safe("_nuxt/app.js"));
        assert!(is_safe("favicon.ico"));
        for bad in [
            "", "../x", "a/../b", "a//b", "./a", "a\\b", "%2e%2e/x", "a/",
        ] {
            assert!(!is_safe(bad), "{bad}");
        }
    }
}
