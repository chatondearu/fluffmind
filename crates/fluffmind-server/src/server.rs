//! HTTP API of the core (PLAN-043 R1, R2a). The Node server calls it with the workspace id
//! as the vault id; the guards are copied from `fluffmind-daemon` (frozen).
//!
//! `GET /health` · `GET /core/v1/vaults/{vault}/notes` (list + folders) ·
//! `GET|PUT|PATCH|DELETE /core/v1/vaults/{vault}/notes/{*id}` ·
//! `POST /core/v1/vaults/{vault}/folders` · `PATCH|DELETE /core/v1/vaults/{vault}/folders/{*path}`

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Query, Request, State};
use axum::http::{header, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::config::{is_loopback, VaultEntry};
use crate::vault::{Vault, VaultError};

/// Notes are text; this only bounds a runaway client.
const BODY_LIMIT: usize = 16 * 1024 * 1024;

pub struct Config {
    pub vaults: Vec<VaultEntry>,
    /// Bearer token; `None` disables the gate (loopback only, enforced at startup).
    pub token: Option<String>,
}

struct AppState {
    vaults: HashMap<String, Vault>,
    token: Option<String>,
}

type Shared = Arc<AppState>;

pub struct ApiError(StatusCode, String);

impl ApiError {
    fn bad_request(message: &str) -> Self {
        Self(StatusCode::BAD_REQUEST, message.to_string())
    }
}

impl From<VaultError> for ApiError {
    fn from(error: VaultError) -> Self {
        match error {
            VaultError::Invalid(m) => Self(StatusCode::BAD_REQUEST, m),
            VaultError::NotFound(m) => Self(StatusCode::NOT_FOUND, m),
            VaultError::Conflict(m) => Self(StatusCode::CONFLICT, m),
            VaultError::Io(e) => Self(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

/// Opens (canonicalizes) every vault root; a missing folder fails startup.
pub fn router(config: Config) -> Result<Router, String> {
    let vaults = config
        .vaults
        .iter()
        .map(|entry| {
            let vault = Vault::open(&entry.path, entry.content_roots.clone())?;
            Ok((entry.id.clone(), vault))
        })
        .collect::<Result<_, String>>()?;
    let state: Shared = Arc::new(AppState {
        vaults,
        token: config.token,
    });
    Ok(Router::new()
        .route("/health", get(health))
        .route("/core/v1/vaults/{vault}/notes", get(list_notes))
        .route(
            "/core/v1/vaults/{vault}/notes/{*id}",
            get(get_note)
                .put(put_note)
                .patch(rename_note)
                .delete(delete_note),
        )
        .route("/core/v1/vaults/{vault}/folders", post(create_folder))
        .route(
            "/core/v1/vaults/{vault}/folders/{*path}",
            patch(rename_folder).delete(delete_folder),
        )
        .fallback(not_found)
        .method_not_allowed_fallback(not_found)
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(middleware::from_fn_with_state(state.clone(), gate))
        .with_state(state))
}

async fn not_found() -> Response {
    (StatusCode::NOT_FOUND, Json(json!({ "error": "Not found" }))).into_response()
}

fn tokens_match(expected: &str, given: &str) -> bool {
    // Constant-time on equal lengths; the length itself is not secret.
    expected.len() == given.len()
        && expected
            .bytes()
            .zip(given.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

/// `Host` names a loopback address (port optional): the same set the bind check accepts.
/// Blocks DNS rebinding on the tokenless loopback server: a rebound page still sends its
/// own hostname.
fn is_loopback_host(host: &str) -> bool {
    let name = match host.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name,
        _ => host,
    };
    let name = name
        .strip_prefix('[')
        .and_then(|n| n.strip_suffix(']'))
        .unwrap_or(name);
    is_loopback(name)
}

/// Writes must be `application/json`: a cross-origin page can only send it after a CORS
/// preflight, which the server never grants (no-cors `text/plain` would otherwise pass).
fn is_json(request: &Request) -> bool {
    request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("application/json"))
}

/// Bearer gate on every route except `/health`; without a token, loopback `Host` only.
/// Every write (DELETE included) must be JSON.
async fn gate(State(state): State<Shared>, request: Request, next: Next) -> Response {
    if state.token.is_none() {
        // A missing Host is not a browser (they always send it): HTTP/1.0 probes and
        // in-process tests.
        let host = request.headers().get(header::HOST);
        if host.is_some_and(|h| !h.to_str().is_ok_and(is_loopback_host)) {
            return ApiError(StatusCode::FORBIDDEN, "Forbidden host".into()).into_response();
        }
    }
    if let Some(token) = &state.token {
        let given = request
            .headers()
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
            .map(|(_, token)| token);
        if request.uri().path() != "/health" && !given.is_some_and(|g| tokens_match(token, g)) {
            return ApiError(StatusCode::UNAUTHORIZED, "Unauthorized".into()).into_response();
        }
    }
    if !matches!(*request.method(), Method::GET | Method::HEAD) && !is_json(&request) {
        return ApiError(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "Content-Type must be application/json".into(),
        )
        .into_response();
    }
    next.run(request).await
}

async fn health() -> Json<Value> {
    Json(json!({ "ok": true }))
}

fn vault<'a>(state: &'a AppState, id: &str) -> Result<&'a Vault, ApiError> {
    state
        .vaults
        .get(id)
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Unknown vault".into()))
}

/// Empty body = `{}`. Keeps the `{ error }` shape for the 413 raised by the body limit.
fn json_body(body: Result<Bytes, BytesRejection>) -> Result<Value, ApiError> {
    let body = body.map_err(|e| ApiError(e.status(), e.body_text()))?;
    if body.iter().all(u8::is_ascii_whitespace) {
        return Ok(json!({}));
    }
    serde_json::from_slice(&body).map_err(|_| ApiError::bad_request("Invalid JSON body"))
}

fn required_str<'a>(body: &'a Value, field: &str) -> Result<&'a str, ApiError> {
    body.get(field)
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| ApiError::bad_request(&format!("Body must include string \"{field}\"")))
}

/// `{ notes, folders }`: the shape of the Node `GET /api/notes`, without `filePath`.
async fn list_notes(
    State(state): State<Shared>,
    UrlPath(vault_id): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    let (notes, folders) = vault(&state, &vault_id)?.list_notes().await?;
    Ok(Json(json!({ "notes": notes, "folders": folders })))
}

/// `{ note: { id, title, frontmatter, content }, links }`: no HTML, no backlinks (R2b).
async fn get_note(
    State(state): State<Shared>,
    UrlPath((vault_id, id)): UrlPath<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    let note = vault(&state, &vault_id)?.read_note(&id).await?;
    Ok(Json(json!(note)))
}

async fn put_note(
    State(state): State<Shared>,
    UrlPath((vault_id, id)): UrlPath<(String, String)>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let vault = vault(&state, &vault_id)?;
    let body = json_body(body)?;
    // Empty content is a valid note; only the type is checked.
    let Some(content) = body.get("content").and_then(Value::as_str) else {
        return Err(ApiError::bad_request(
            "Body must include string \"content\"",
        ));
    };
    let created = vault.write_note(&id, content).await?;
    let status = if created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((
        status,
        Json(json!({
            "id": id,
            "contentHash": format!("{:x}", Sha256::digest(content.as_bytes())),
            "created": created,
        })),
    )
        .into_response())
}

async fn rename_note(
    State(state): State<Shared>,
    UrlPath((vault_id, id)): UrlPath<(String, String)>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let vault = vault(&state, &vault_id)?;
    let body = json_body(body)?;
    let new_id = required_str(&body, "newId")?.trim();
    vault.rename_note(&id, new_id).await?;
    Ok(Json(json!({ "id": new_id })))
}

async fn delete_note(
    State(state): State<Shared>,
    UrlPath((vault_id, id)): UrlPath<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    let deleted = vault(&state, &vault_id)?.delete_note(&id).await?;
    Ok(Json(json!({ "id": id, "deleted": deleted })))
}

async fn create_folder(
    State(state): State<Shared>,
    UrlPath(vault_id): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let vault = vault(&state, &vault_id)?;
    let body = json_body(body)?;
    let path = required_str(&body, "path")?.trim();
    vault.create_folder(path).await?;
    Ok((StatusCode::CREATED, Json(json!({ "path": path }))).into_response())
}

async fn rename_folder(
    State(state): State<Shared>,
    UrlPath((vault_id, path)): UrlPath<(String, String)>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let vault = vault(&state, &vault_id)?;
    let body = json_body(body)?;
    let new_path = required_str(&body, "newPath")?.trim();
    vault.rename_folder(&path, new_path).await?;
    Ok(Json(json!({ "path": new_path })))
}

async fn delete_folder(
    State(state): State<Shared>,
    UrlPath((vault_id, path)): UrlPath<(String, String)>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<Value>, ApiError> {
    let recursive = params
        .get("recursive")
        .is_some_and(|v| v == "1" || v == "true");
    vault(&state, &vault_id)?
        .delete_folder(&path, recursive)
        .await?;
    Ok(Json(json!({ "path": path, "deleted": true })))
}
