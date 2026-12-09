//! The UI (PLAN-043 R4a): the Nuxt SPA built by `pnpm --filter @fluffmind/web run generate`,
//! embedded in release builds (debug builds read the folder from disk), with the SPA shell
//! as the fallback for client-side routes.

use std::borrow::Cow;
use std::path::Path;

use axum::http::{header, StatusCode};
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

/// A file of the build, or the SPA shell for any other path. `dir` replaces the embedded
/// build (tests).
pub async fn serve(dir: Option<&Path>, path: &str) -> Response {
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
            return (
                [
                    (header::CONTENT_TYPE, content_type(path)),
                    (header::CACHE_CONTROL, cache),
                    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
                ],
                data,
            )
                .into_response();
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
