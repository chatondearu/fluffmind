//! Vault HTML pages (ADR-033; PRD-051 viewer): `.html` / `.htm` files the index records during
//! its walk, listed at `GET /api/pages` and served at `GET|HEAD /api/pages/{*path}` with the
//! `read` role on the UI vault (`?vault=`). A page runs its own script, so it is only ever
//! answered with `HEADERS`: a sandbox without `allow-same-origin`, hence an opaque origin that
//! holds no session. Not an attachment: `attachments::TYPES` and its CSP stay as they are.
//! A writer saves one with `PUT` (PRD-051 edit), over the hash its `GET` gave as `ETag`.

use axum::body::{Body, Bytes};
use axum::extract::rejection::BytesRejection;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Extension, Json, Router};
use serde_json::{json, Value};

use crate::api::Ui;
use crate::server::{json_body, required_str, ApiError, Shared};
use crate::snapshot::Actor;
use crate::vault::{page_hash, read_page};

/// The most a page may weigh to be served or saved (ADR-033, H8b).
pub(crate) const MAX_PAGE: u64 = 25 * 1024 * 1024;

/// The most a save's JSON body may hold: `MAX_PAGE` of text with room for JSON escaping. A text
/// dense in `\u` escapes (control characters) can reach it below `MAX_PAGE`.
pub(crate) const BODY_LIMIT: usize = 2 * MAX_PAGE as usize + 1024 * 1024;

/// `GET /api/pages` answers at most this many (`truncated` says when more exist).
const MAX_LISTED: usize = 20_000;

/// ADR-033's header, verbatim. Never add `allow-same-origin`: with `allow-scripts` on the app
/// origin it removes the sandbox.
pub(crate) const CSP: &str = "sandbox allow-scripts allow-forms allow-downloads; default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; connect-src https:; form-action 'none'; base-uri 'none'; object-src 'none'; worker-src 'none'; frame-ancestors 'self'";

/// The headers this binary sets on every page it answers, its own or a remote vault's (H13a).
pub(crate) const HEADERS: [(HeaderName, &str); 7] = [
    crate::spa::EMBEDDER_POLICY,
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

/// The requests that get `Cross-Origin-Resource-Policy: cross-origin` over `HEADERS`: a frame
/// loaded by the app (`same-origin`) or by a link inside a page (`cross-site`, its origin being
/// opaque). A page's sandbox gives it an opaque origin, and Firefox then fails `same-origin`
/// under the shell's embedder policy (card android-12). Another loopback port is `same-site`
/// and keeps `same-origin`; another website cannot frame a page (`frame-ancestors`). The
/// browser sets these headers; no web content can.
pub(crate) fn framed_by_app(request: &HeaderMap) -> Option<(HeaderName, HeaderValue)> {
    let is = |name: &str, value: &str| request.get(name).is_some_and(|got| got == value);
    let framed = is("sec-fetch-dest", "iframe")
        && (is("sec-fetch-site", "same-origin") || is("sec-fetch-site", "cross-site"));
    framed.then(|| {
        (
            HeaderName::from_static("cross-origin-resource-policy"),
            HeaderValue::from_static("cross-origin"),
        )
    })
}

pub(crate) fn routes() -> Router<Shared> {
    Router::new().route("/api/pages", get(list)).route(
        "/api/pages/{*path}",
        get(serve)
            .put(save)
            .layer(DefaultBodyLimit::max(BODY_LIMIT)),
    )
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

/// One page, read from the handle `Vault::open_page` opened; its size is read on that handle
/// before any byte is. Held in memory so the `ETag` (the content hash a save names) is that of
/// the bytes sent. `HEAD` is the same answer without its body (axum's `get`).
async fn serve(
    Ui(_, vault): Ui,
    UrlPath(path): UrlPath<String>,
    request: HeaderMap,
) -> Result<Response, ApiError> {
    let (file, meta) = vault.open_page(&path).await?;
    if meta.len() > MAX_PAGE {
        return Err(too_large());
    }
    let raw = read_page(file, meta.len()).await?;
    let mut response = (
        HEADERS,
        [
            (header::CONTENT_LENGTH, raw.len().to_string()),
            (header::ETAG, format!("\"{}\"", page_hash(&raw))),
        ],
        Body::from(raw),
    )
        .into_response();
    if let Some((name, value)) = framed_by_app(&request) {
        response.headers_mut().insert(name, value);
    }
    Ok(response)
}

/// `PUT /api/pages/{*path}?vault=` `{ text, expectedContentHash }` (the `write` role):
/// `{ contentHash }`. An existing page only (`Vault::write_page`).
async fn save(
    State(state): State<Shared>,
    Extension(actor): Extension<Actor>,
    Ui(vault_id, vault): Ui,
    UrlPath(path): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let body = json_body(body)?;
    let text = body
        .get("text")
        .and_then(Value::as_str)
        .ok_or_else(|| ApiError::bad_request("Body must include string \"text\""))?;
    let expected = required_str(&body, "expectedContentHash")?;
    let path = path.trim();
    let snapshot = crate::server::snapshotter(&state, &vault_id)?;
    let tree_error = |e: String| ApiError(StatusCode::INTERNAL_SERVER_ERROR, e, None);
    let held = vault.write_lock().lock_owned().await;
    // A GitHub vault's caps, as for an upload; a save that does not grow is never refused.
    let size = text.len() as u64;
    let grows = vault
        .open_page(path)
        .await
        .is_ok_and(|(_, meta)| size > meta.len());
    if grows && !snapshot.tree_room(size).await.map_err(tree_error)? {
        return Ok(crate::attachments::tree_limit());
    }
    let (hash, grew) = vault.write_page(&held, path, text, expected).await?;
    if grew {
        snapshot.tree_uploaded(path, size).await;
    }
    drop(held);
    state.emit(&actor, &vault_id, "page", Some(path));
    Ok(Json(json!({ "contentHash": hash })).into_response())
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
