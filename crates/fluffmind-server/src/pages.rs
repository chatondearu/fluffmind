//! Vault HTML pages (ADR-033; PRD-051 viewer): `.html` / `.htm` files the index records during
//! its walk, listed at `GET /api/pages` and served at `GET|HEAD /api/pages/{*path}` with the
//! `read` role on the UI vault (`?vault=`). A page runs its own script, so it is only ever
//! answered with `HEADERS`: a sandbox without `allow-same-origin`, hence an opaque origin that
//! holds no session. Not an attachment: `attachments::TYPES` and its CSP stay as they are.

use axum::body::Body;
use axum::extract::Path as UrlPath;
use axum::http::{header, HeaderName, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};
use tokio::io::AsyncReadExt;
use tokio_util::io::ReaderStream;

use crate::api::Ui;
use crate::server::{ApiError, Shared};

/// The most a page may weigh to be served (ADR-033, H8b).
pub(crate) const MAX_PAGE: u64 = 25 * 1024 * 1024;

/// `GET /api/pages` answers at most this many (`truncated` says when more exist).
const MAX_LISTED: usize = 20_000;

/// ADR-033's header, verbatim. Never add `allow-same-origin`: with `allow-scripts` on the app
/// origin it removes the sandbox.
pub(crate) const CSP: &str = "sandbox allow-scripts allow-forms allow-downloads; default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; connect-src https:; form-action 'none'; base-uri 'none'; object-src 'none'; worker-src 'none'; frame-ancestors 'self'";

/// The headers this binary sets on every page it answers, its own or a remote vault's (H13a).
pub(crate) const HEADERS: [(HeaderName, &str); 6] = [
    (header::CONTENT_TYPE, "text/html; charset=utf-8"),
    (header::CONTENT_SECURITY_POLICY, CSP),
    (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    (header::REFERRER_POLICY, "no-referrer"),
    (
        HeaderName::from_static("cross-origin-resource-policy"),
        "same-origin",
    ),
    (header::CACHE_CONTROL, "private, no-cache"),
];

pub(crate) fn routes() -> Router<Shared> {
    Router::new()
        .route("/api/pages", get(list))
        .route("/api/pages/{*path}", get(serve))
}

/// A vault-relative path the index records as a page: `.html` / `.htm` (any case) and no
/// segment starting with `.`.
pub(crate) fn is_page(rel: &str) -> bool {
    !rel.split('/').any(|segment| segment.starts_with('.'))
        && rel.rsplit_once('.').is_some_and(|(_, ext)| {
            ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm")
        })
}

pub(crate) fn too_large() -> ApiError {
    ApiError::new(
        StatusCode::PAYLOAD_TOO_LARGE,
        "The page is larger than 25 MB",
    )
}

/// `{ pages: [{ path, size }], truncated }`, sorted by path, from the index.
async fn list(Ui(_, vault): Ui) -> Result<Json<Value>, ApiError> {
    let all = vault.pages().await?;
    let truncated = all.len() > MAX_LISTED;
    let pages: Vec<Value> = all
        .into_iter()
        .take(MAX_LISTED)
        .map(|(path, size)| json!({ "path": path, "size": size }))
        .collect();
    Ok(Json(json!({ "pages": pages, "truncated": truncated })))
}

/// One page, streamed from the handle `Vault::open_page` opened; its size is read on that
/// handle before any byte goes out. `HEAD` is the same answer without its body (axum's `get`).
async fn serve(Ui(_, vault): Ui, UrlPath(path): UrlPath<String>) -> Result<Response, ApiError> {
    let (file, meta) = vault.open_page(&path).await?;
    let size = meta.len();
    if size > MAX_PAGE {
        return Err(too_large());
    }
    // Bounded by the size it had when opened: a file growing meanwhile stays under the cap.
    let body = ReaderStream::new(tokio::fs::File::from_std(file).take(size));
    Ok((
        HEADERS,
        [(header::CONTENT_LENGTH, size.to_string())],
        Body::from_stream(body),
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_paths() {
        for page in ["a.html", "dir/B.HTM", "x.y.Html"] {
            assert!(is_page(page), "{page}");
        }
        for other in ["a.md", "html", "a.xhtml", ".a.html", ".git/a.html", "a.svg"] {
            assert!(!is_page(other), "{other}");
        }
    }

    #[test]
    fn the_sandbox_has_no_same_origin() {
        assert!(CSP.starts_with("sandbox allow-scripts allow-forms allow-downloads; "));
        for token in [
            "allow-same-origin",
            "allow-popups",
            "allow-top-navigation",
            "allow-modals",
        ] {
            assert!(!CSP.contains(token), "{token}");
        }
    }
}
