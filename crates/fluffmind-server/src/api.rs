//! The front door's `/api/*` (PLAN-043 R4a): the Node routes the SPA calls in solo mode,
//! with the same request and answer shapes, on the first configured vault (in team mode, the
//! first one the member can read). There is no Git on the save path, so `committed` and
//! `pushed` are always false. Any other `/api/*` request goes to `FLUFFMIND_LEGACY_URL`
//! when it is set, else 404.

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::extract::rejection::BytesRejection;
use axum::extract::{FromRequestParts, Path as UrlPath, Query, Request, State};
use axum::http::request::Parts;
use axum::http::{Method, StatusCode, Uri, Version};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Extension, Json, Router};
use hyper_util::client::legacy::connect::HttpConnector;
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;
use serde_json::{json, Value};
use tokio_stream::wrappers::errors::BroadcastStreamRecvError;
use tokio_stream::{Stream, StreamExt};

use crate::server::{
    delivery, json_body, required_str, ticks, ApiError, AppState, Delivery, Shared, UiVault,
};
use crate::team::Member;
use crate::vault::{Save, Vault};

pub(crate) fn routes() -> Router<Shared> {
    Router::new()
        .route("/api/notes", get(list_notes).post(create_note))
        .route(
            "/api/notes/{*id}",
            get(read_note)
                .put(save_note)
                .patch(rename_note)
                .delete(delete_note),
        )
        .route("/api/folders", post(create_folder))
        .route(
            "/api/folders/{*path}",
            patch(rename_folder).delete(delete_folder),
        )
        .route("/api/graph", get(graph))
        .route("/api/sync-status", get(sync_status))
        .route("/api/sync/snapshot", post(snapshot_now))
        .route("/api/events", get(events))
}

/// The vault the UI edits: the one the gate chose for a team member (`UiVault`), else the
/// first one configured (`--vault` = `default`).
// shortcut: one vault per UI; the vault switcher (PRD-044 UI-3) picks among them.
pub(crate) struct Ui(String, Arc<Vault>);

impl FromRequestParts<Shared> for Ui {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &Shared) -> Result<Self, ApiError> {
        let id = match parts.extensions.get::<UiVault>() {
            Some(ui) => ui.0.clone(),
            None => state
                .first_vault()
                .ok_or_else(|| ApiError::not_found("No vault configured"))?,
        };
        let vault = crate::server::vault(state, &id)?;
        Ok(Self(id, vault))
    }
}

fn written(extra: Value) -> Json<Value> {
    let mut body = json!({ "committed": false, "pushed": false });
    if let (Value::Object(body), Value::Object(extra)) = (&mut body, extra) {
        body.extend(extra);
    }
    Json(body)
}

/// Node's `/api/folders` paths drop their outer slashes.
fn folder_path(raw: &str) -> &str {
    raw.trim().trim_matches('/')
}

async fn list_notes(Ui(_, vault): Ui) -> Result<Json<Value>, ApiError> {
    let (notes, folders) = vault.list_notes().await?;
    Ok(Json(json!({ "notes": notes, "folders": folders })))
}

async fn read_note(
    Ui(_, vault): Ui,
    UrlPath(id): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(vault.read_note(&id).await?)))
}

/// `{ content, frontmatter?, expectedContentHash? }`, checked as Node checks it.
fn save_fields(body: &Value, create_only: bool) -> Result<Save<'_>, ApiError> {
    let content = body
        .get("content")
        .and_then(Value::as_str)
        .ok_or_else(|| ApiError::bad_request("Missing \"content\" in request body"))?;
    let frontmatter = match body.get("frontmatter") {
        None => None,
        Some(Value::Object(map)) => Some(map),
        Some(_) => {
            return Err(ApiError::bad_request(
                "\"frontmatter\" must be a plain object",
            ))
        }
    };
    let expected = match body.get("expectedContentHash") {
        None => None,
        Some(Value::String(h)) if h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()) => {
            Some(h.as_str())
        }
        Some(_) => {
            return Err(ApiError::bad_request(
                "\"expectedContentHash\" must be a sha256 hex digest",
            ))
        }
    };
    Ok(Save {
        body: content,
        frontmatter,
        expected_hash: expected,
        create_only,
    })
}

async fn save(
    state: &AppState,
    ui: Ui,
    id: &str,
    body: &Value,
    create_only: bool,
) -> Result<Json<Value>, ApiError> {
    let Ui(vault_id, vault) = ui;
    let (created, hash) = vault.save_note(id, save_fields(body, create_only)?).await?;
    state.emit(
        &vault_id,
        if created { "created" } else { "changed" },
        Some(id),
    );
    Ok(written(json!({ "contentHash": hash })))
}

/// Creates a note; an existing id is a 409 (updates go through `PUT`).
async fn create_note(
    State(state): State<Shared>,
    ui: Ui,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let body = json_body(body)?;
    let id = required_str(&body, "id")?.trim().to_string();
    save(&state, ui, &id, &body, true).await
}

async fn save_note(
    State(state): State<Shared>,
    ui: Ui,
    UrlPath(id): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    save(&state, ui, &id, &json_body(body)?, false).await
}

/// `{ newId }`, or `{ folder }` to move the note under that folder with its own name.
async fn rename_note(
    State(state): State<Shared>,
    Ui(vault_id, vault): Ui,
    UrlPath(id): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let body = json_body(body)?;
    let mut target = body
        .get("newId")
        .and_then(Value::as_str)
        .map_or(String::new(), |s| s.trim().to_string());
    if target.is_empty() {
        if let Some(folder) = body.get("folder").and_then(Value::as_str) {
            let name = id.rsplit('/').next().unwrap_or(&id);
            let folder = folder_path(folder);
            target = if folder.is_empty() {
                name.to_string()
            } else {
                format!("{folder}/{name}")
            };
        }
    }
    if target.is_empty() {
        return Err(ApiError::bad_request(
            "Missing \"newId\" or \"folder\" in request body",
        ));
    }
    vault.rename_note(&id, &target).await?;
    state.pins_moved(&vault_id, &id, Some(&target), false);
    state.emit(&vault_id, "deleted", Some(&id));
    state.emit(&vault_id, "created", Some(&target));
    Ok(written(json!({ "id": target })))
}

async fn delete_note(
    State(state): State<Shared>,
    Ui(vault_id, vault): Ui,
    UrlPath(id): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    if vault.delete_note(&id).await? {
        state.pins_moved(&vault_id, &id, None, false);
        state.emit(&vault_id, "deleted", Some(&id));
    }
    Ok(written(json!({})))
}

async fn create_folder(
    State(state): State<Shared>,
    Ui(vault_id, vault): Ui,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let body = json_body(body)?;
    let path = folder_path(body.get("path").and_then(Value::as_str).unwrap_or(""));
    if path.is_empty() {
        return Err(ApiError::bad_request("Folder path is required."));
    }
    vault.create_folder(path).await?;
    state.emit(&vault_id, "tree", None);
    Ok(Json(json!({ "path": path })))
}

async fn rename_folder(
    State(state): State<Shared>,
    Ui(vault_id, vault): Ui,
    UrlPath(path): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let body = json_body(body)?;
    let new_path = folder_path(body.get("newPath").and_then(Value::as_str).unwrap_or(""));
    if new_path.is_empty() {
        return Err(ApiError::bad_request("Missing \"newPath\" in request body"));
    }
    vault.rename_folder(folder_path(&path), new_path).await?;
    state.pins_moved(&vault_id, folder_path(&path), Some(new_path), true);
    state.emit(&vault_id, "tree", None);
    Ok(written(json!({ "path": new_path })))
}

async fn delete_folder(
    State(state): State<Shared>,
    Ui(vault_id, vault): Ui,
    UrlPath(path): UrlPath<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<Value>, ApiError> {
    let recursive = params
        .get("recursive")
        .is_some_and(|v| v == "1" || v == "true");
    vault.delete_folder(folder_path(&path), recursive).await?;
    state.pins_moved(&vault_id, folder_path(&path), None, true);
    state.emit(&vault_id, "tree", None);
    Ok(written(json!({})))
}

async fn graph(Ui(_, vault): Ui) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(vault.graph().await?)))
}

/// `{ snapshot }`, as Node answers for a core-backed vault (R3).
async fn sync_status(
    State(state): State<Shared>,
    Ui(vault_id, _): Ui,
) -> Result<Json<Value>, ApiError> {
    let snapshot = crate::server::snapshotter(&state, &vault_id)?.status();
    Ok(Json(json!({ "snapshot": snapshot })))
}

async fn snapshot_now(
    State(state): State<Shared>,
    Ui(vault_id, _): Ui,
) -> Result<Json<Value>, ApiError> {
    let snapshot = crate::server::snapshotter(&state, &vault_id)?.run().await;
    Ok(Json(json!({ "snapshot": snapshot })))
}

/// The UI vault's changes as Server-Sent Events in Node's `vault-invalidate` shape (the
/// SPA's `useVaultInvalidate`); a lagged subscriber gets one `index` event. A team member's
/// stream ends with their session and skips the vault once they lose access
/// (`server::delivery`).
async fn events(
    State(state): State<Shared>,
    Ui(vault_id, _): Ui,
    member: Option<Extension<Member>>,
) -> Sse<impl Stream<Item = Result<Event, axum::Error>>> {
    let member = member.map(|m| m.0);
    let stream = ticks(&state)
        .map(move |item| {
            let mut event = json!({ "type": "vault-invalidate", "workspaceId": vault_id });
            match item {
                // A session ended somewhere: is it this one?
                None => match delivery(&state, member.as_ref(), None) {
                    Delivery::End => return None,
                    _ => return Some(None),
                },
                Some(Ok(change)) if change.vault != vault_id => return Some(None),
                Some(Ok(change)) => {
                    match delivery(&state, member.as_ref(), Some(&vault_id)) {
                        Delivery::Send => {}
                        Delivery::Skip => return Some(None),
                        Delivery::End => return None,
                    }
                    match change.id {
                        Some(id) => {
                            event["reason"] = "note-write".into();
                            event["noteId"] = id.into();
                        }
                        None => event["reason"] = "index".into(),
                    }
                }
                Some(Err(BroadcastStreamRecvError::Lagged(_))) => event["reason"] = "index".into(),
            }
            Some(Some(Event::default().json_data(event)))
        })
        .take_while(Option::is_some)
        .filter_map(|item| item.flatten());
    Sse::new(stream).keep_alive(KeepAlive::default())
}

// --- Legacy proxy ---------------------------------------------------------------------------

/// The Node server for the `/api/*` routes not ported yet (`FLUFFMIND_LEGACY_URL`).
pub struct Legacy {
    /// `http://host[:port]`, no trailing slash.
    base: String,
    client: Client<HttpConnector, Body>,
}

/// Hop-by-hop headers (RFC 9110 § 7.6.1) and `Host`, which the client sets from the target.
const HOP_HEADERS: [&str; 7] = [
    "host",
    "connection",
    "keep-alive",
    "proxy-connection",
    "te",
    "trailer",
    "upgrade",
];

impl Legacy {
    /// An `http://` origin: no path, query or credentials (the proxy only adds the request's
    /// own path).
    pub fn new(url: &str) -> Result<Self, String> {
        let base = url.trim().trim_end_matches('/');
        let uri: Uri = base
            .parse()
            .map_err(|_| format!("FLUFFMIND_LEGACY_URL \"{base}\" is not a URL"))?;
        let plain = uri.scheme_str() == Some("http")
            && uri.authority().is_some_and(|a| !a.as_str().contains('@'))
            && uri.path_and_query().is_none_or(|p| p.as_str() == "/");
        if !plain {
            return Err(format!(
                "FLUFFMIND_LEGACY_URL must be an http://host:port origin, got \"{base}\""
            ));
        }
        Ok(Self {
            base: base.to_string(),
            client: Client::builder(TokioExecutor::new()).build_http(),
        })
    }

    async fn forward(&self, mut request: Request) -> Response {
        let path = request.uri().path_and_query().map_or("/", |p| p.as_str());
        let Ok(uri) = format!("{}{path}", self.base).parse::<Uri>() else {
            return ApiError::bad_request("Invalid request path").into_response();
        };
        *request.uri_mut() = uri;
        *request.version_mut() = Version::HTTP_11;
        for name in HOP_HEADERS {
            request.headers_mut().remove(name);
        }
        crate::auth::strip_session_cookie(request.headers_mut());
        match self.client.request(request).await {
            Ok(response) => {
                let mut response = response.map(Body::new);
                for name in HOP_HEADERS {
                    response.headers_mut().remove(name);
                }
                response
            }
            Err(e) => ApiError::new(
                StatusCode::BAD_GATEWAY,
                &format!("Legacy server unreachable: {e}"),
            )
            .into_response(),
        }
    }
}

/// Unrouted requests (and wrong methods): `/api/*` to the legacy server or 404, a `GET`
/// elsewhere to the SPA (except the core's own `/core/` and `/health`), the rest 404.
pub(crate) async fn fallback(State(state): State<Shared>, request: Request) -> Response {
    let path = request.uri().path();
    if path == "/api" || path.starts_with("/api/") {
        return match &state.legacy {
            Some(legacy) => legacy.forward(request).await,
            None => ApiError::not_found("Not found").into_response(),
        };
    }
    let is_read = matches!(*request.method(), Method::GET | Method::HEAD);
    if is_read && !path.starts_with("/core/") && path != "/health" {
        return crate::spa::serve(state.spa_dir.as_deref(), path).await;
    }
    ApiError::not_found("Not found").into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_url_is_a_plain_http_origin() {
        assert_eq!(
            Legacy::new(" http://127.0.0.1:3000/ ").unwrap().base,
            "http://127.0.0.1:3000"
        );
        for bad in [
            "",
            "127.0.0.1:3000",
            "https://example.com",
            "http://user:pw@127.0.0.1:3000",
            "http://127.0.0.1:3000/app",
            "http://127.0.0.1:3000/?x=1",
        ] {
            assert!(Legacy::new(bad).is_err(), "{bad}");
        }
    }
}
