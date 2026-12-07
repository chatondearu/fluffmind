//! HTTP API of the core (PLAN-043 R1, R2a, R2b). The Node server calls it with the
//! workspace id as the vault id; the guards are copied from `fluffmind-daemon` (frozen).
//!
//! `GET /health` · `GET /core/v1/events` (SSE) · `GET /core/v1/vaults/{vault}/notes`
//! (list + folders) · `GET …/graph` · `GET …/search?q=&limit=` ·
//! `GET|PUT|PATCH|DELETE /core/v1/vaults/{vault}/notes/{*id}` ·
//! `POST /core/v1/vaults/{vault}/folders` · `PATCH|DELETE /core/v1/vaults/{vault}/folders/{*path}` ·
//! `GET|POST /core/v1/vaults/{vault}/snapshot` (R3: status, "Snapshot now")
//!
//! R4a, the front door for solo instances: the UI's `/api/*` (`api.rs`, unported routes to
//! `FLUFFMIND_LEGACY_URL`) and the SPA (`spa.rs`) for every other `GET`.
//!
//! R4b, the solo lock (`auth.rs`): `GET|POST /login`, `POST /logout`; the gate asks every
//! other route for a session.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Query, Request, State};
use axum::http::{header, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::sync::broadcast;
use tokio_stream::wrappers::errors::BroadcastStreamRecvError;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::{Stream, StreamExt};

use crate::api::{self, Legacy};
use crate::auth::{self, Lock, Secret, Solo};
use crate::config::{is_loopback, VaultEntry};
use crate::snapshot::{Snapshotter, Status};
use crate::vault::{Vault, VaultError};

/// Notes are text; this only bounds a runaway client.
const BODY_LIMIT: usize = 16 * 1024 * 1024;

#[derive(Default)]
pub struct Config {
    /// The first one is the vault the UI edits (`api.rs`).
    pub vaults: Vec<VaultEntry>,
    /// Bearer token; `None` disables the gate (auth mode `none`: loopback only unless
    /// `allow_open`, enforced at startup).
    pub token: Option<String>,
    /// `FLUFFMIND_ALLOW_OPEN=1`: without a token, also answer non-loopback `Host` headers.
    pub allow_open: bool,
    /// `FLUFFMIND_LEGACY_URL`: where unported `/api/*` requests go.
    pub legacy: Option<Legacy>,
    /// Serve the SPA from this folder instead of the build embedded in the binary (tests).
    pub spa_dir: Option<PathBuf>,
    /// The host `git` (`snapshot::find_git`); `None` = snapshots `unavailable`.
    pub git: Option<PathBuf>,
    /// Idle time after the last save before a snapshot (`snapshot::DEFAULT_IDLE`).
    pub snapshot_idle: Duration,
    /// Solo lock (R4b): every route except `/health` and `/login` needs a session (or the
    /// bearer token, when set). It must be the lock of `data_dir`'s `fluffmind.toml`, which
    /// each login reads again.
    pub lock: Option<Lock>,
    /// Holds `fluffmind.db` (sessions); required with `lock`.
    pub data_dir: Option<PathBuf>,
    /// `Secure` session cookie: the server is reached over the network (non-loopback bind),
    /// which must be HTTPS.
    pub secure_cookie: bool,
}

/// A change made through this API, sent on `GET /core/v1/events`. `change` is
/// `created`, `changed` or `deleted` (with the note `id`), or `tree` after a folder
/// change. Like Node's vault invalidate events, edits made outside the API send nothing.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct VaultEvent {
    pub(crate) vault: String,
    change: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) id: Option<String>,
}

/// Events buffered per subscriber; a slower one gets `{ "change": "lagged" }` and should
/// refetch everything.
const EVENT_BUFFER: usize = 256;

pub(crate) struct AppState {
    vaults: HashMap<String, Vault>,
    snapshots: HashMap<String, Arc<Snapshotter>>,
    pub(crate) ui_vault: Option<String>,
    token: Option<String>,
    allow_open: bool,
    pub(crate) legacy: Option<Legacy>,
    pub(crate) spa_dir: Option<PathBuf>,
    pub(crate) events: broadcast::Sender<VaultEvent>,
    pub(crate) solo: Option<Solo>,
}

impl AppState {
    /// Every successful change goes through here: it also schedules the vault's snapshot.
    pub(crate) fn emit(&self, vault: &str, change: &'static str, id: Option<&str>) {
        if let Some(snapshot) = self.snapshots.get(vault) {
            snapshot.touched();
        }
        // No subscriber is not an error.
        let _ = self.events.send(VaultEvent {
            vault: vault.to_string(),
            change,
            id: id.map(|id| id.trim().to_string()),
        });
    }
}

pub(crate) type Shared = Arc<AppState>;

pub struct ApiError(StatusCode, String);

impl ApiError {
    pub(crate) fn new(status: StatusCode, message: &str) -> Self {
        Self(status, message.to_string())
    }

    pub(crate) fn bad_request(message: &str) -> Self {
        Self::new(StatusCode::BAD_REQUEST, message)
    }

    pub(crate) fn not_found(message: &str) -> Self {
        Self::new(StatusCode::NOT_FOUND, message)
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
    let mut vaults = HashMap::new();
    let mut snapshots = HashMap::new();
    for entry in &config.vaults {
        let vault = Vault::open(&entry.path, entry.content_roots.clone())?;
        let snapshot = Snapshotter::new(
            entry.git,
            config.git.clone(),
            entry.git_init,
            entry.path.clone(),
            config.snapshot_idle,
            vault.write_lock(),
        );
        vaults.insert(entry.id.clone(), vault);
        snapshots.insert(entry.id.clone(), Arc::new(snapshot));
    }
    let solo = match config.lock {
        Some(lock) => {
            let dir = config
                .data_dir
                .as_deref()
                .ok_or("A lock needs a data dir for its sessions")?;
            Some(Solo::new(lock, dir, config.secure_cookie)?)
        }
        None => None,
    };
    let state: Shared = Arc::new(AppState {
        vaults,
        snapshots,
        ui_vault: config.vaults.first().map(|entry| entry.id.clone()),
        token: config.token,
        allow_open: config.allow_open,
        legacy: config.legacy,
        spa_dir: config.spa_dir,
        events: broadcast::channel(EVENT_BUFFER).0,
        solo,
    });
    let routes = match state.solo {
        Some(_) => api::routes().merge(auth::routes()),
        None => api::routes(),
    };
    Ok(routes
        .route("/health", get(health))
        .route("/core/v1/events", get(events))
        .route("/core/v1/vaults/{vault}/notes", get(list_notes))
        .route("/core/v1/vaults/{vault}/graph", get(graph))
        .route("/core/v1/vaults/{vault}/search", get(search))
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
        .route(
            "/core/v1/vaults/{vault}/snapshot",
            get(snapshot_status).post(snapshot_now),
        )
        .fallback(api::fallback)
        .method_not_allowed_fallback(api::fallback)
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(middleware::from_fn_with_state(state.clone(), gate))
        .with_state(state))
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

fn has_bearer(token: &str, request: &Request) -> bool {
    request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .is_some_and(|(_, given)| tokens_match(token, given))
}

/// Every route except `/health` (and `/login` when locked) needs the bearer token (when
/// set) or a solo-lock session (when locked); a page request without either gets the lock
/// page. Without a token or a password, loopback `Host` only (unless
/// `FLUFFMIND_ALLOW_OPEN=1`). Every write (DELETE included) must be JSON: with no CORS ever
/// granted, that keeps other sites' pages from writing (the UI's CSRF guard).
async fn gate(State(state): State<Shared>, request: Request, next: Next) -> Response {
    let password = state.solo.as_ref().map(Solo::secret) == Some(Secret::Password);
    if state.token.is_none() && !state.allow_open && !password {
        // A missing Host is not a browser (they always send it): HTTP/1.0 probes and
        // in-process tests.
        let host = request.headers().get(header::HOST);
        if host.is_some_and(|h| !h.to_str().is_ok_and(is_loopback_host)) {
            return ApiError(StatusCode::FORBIDDEN, "Forbidden host".into()).into_response();
        }
    }
    let path = request.uri().path();
    let public = path == "/health" || (state.solo.is_some() && path == "/login");
    if !public && (state.token.is_some() || state.solo.is_some()) {
        let allowed = state
            .token
            .as_deref()
            .is_some_and(|token| has_bearer(token, &request))
            || state
                .solo
                .as_ref()
                .is_some_and(|solo| solo.has_session(request.headers()));
        if !allowed {
            let is_page = matches!(*request.method(), Method::GET | Method::HEAD)
                && !path.starts_with("/api/")
                && !path.starts_with("/core/");
            return match &state.solo {
                Some(solo) if is_page => {
                    auth::lock_page(solo.secret(), request.headers(), StatusCode::UNAUTHORIZED)
                }
                _ => ApiError(StatusCode::UNAUTHORIZED, "Unauthorized".into()).into_response(),
            };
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

pub(crate) fn vault<'a>(state: &'a AppState, id: &str) -> Result<&'a Vault, ApiError> {
    state
        .vaults
        .get(id)
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Unknown vault".into()))
}

/// Empty body = `{}`. Keeps the `{ error }` shape for the 413 raised by the body limit.
pub(crate) fn json_body(body: Result<Bytes, BytesRejection>) -> Result<Value, ApiError> {
    let body = body.map_err(|e| ApiError(e.status(), e.body_text()))?;
    if body.iter().all(u8::is_ascii_whitespace) {
        return Ok(json!({}));
    }
    serde_json::from_slice(&body).map_err(|_| ApiError::bad_request("Invalid JSON body"))
}

pub(crate) fn required_str<'a>(body: &'a Value, field: &str) -> Result<&'a str, ApiError> {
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

/// Every vault's changes as Server-Sent Events, one JSON `VaultEvent` per message.
async fn events(
    State(state): State<Shared>,
) -> Sse<impl Stream<Item = Result<Event, axum::Error>>> {
    let stream = BroadcastStream::new(state.events.subscribe()).map(|item| match item {
        Ok(event) => Event::default().json_data(event),
        Err(BroadcastStreamRecvError::Lagged(missed)) => {
            Event::default().json_data(json!({ "change": "lagged", "missed": missed }))
        }
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

/// `{ nodes, edges }`, as the Node `GET /api/graph`.
async fn graph(
    State(state): State<Shared>,
    UrlPath(vault_id): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    let graph = vault(&state, &vault_id)?.graph().await?;
    Ok(Json(json!(graph)))
}

/// `[{ id, title }]`, as the MCP `search_notes` tool and `GET /api/agent/notes/search`
/// (`limit` defaults to 20).
async fn search(
    State(state): State<Shared>,
    UrlPath(vault_id): UrlPath<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<Value>, ApiError> {
    let query = params.get("q").cloned().unwrap_or_default();
    let limit = params
        .get("limit")
        .and_then(|l| l.trim().parse().ok())
        .unwrap_or(20);
    let hits = vault(&state, &vault_id)?.search(query, limit).await?;
    Ok(Json(json!(hits)))
}

/// `{ note: { id, title, frontmatter, content }, links, backlinks }`: no HTML.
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
    let (status, change) = if created {
        (StatusCode::CREATED, "created")
    } else {
        (StatusCode::OK, "changed")
    };
    state.emit(&vault_id, change, Some(&id));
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
    state.emit(&vault_id, "deleted", Some(&id));
    state.emit(&vault_id, "created", Some(new_id));
    Ok(Json(json!({ "id": new_id })))
}

async fn delete_note(
    State(state): State<Shared>,
    UrlPath((vault_id, id)): UrlPath<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    let deleted = vault(&state, &vault_id)?.delete_note(&id).await?;
    if deleted {
        state.emit(&vault_id, "deleted", Some(&id));
    }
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
    state.emit(&vault_id, "tree", None);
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
    state.emit(&vault_id, "tree", None);
    Ok(Json(json!({ "path": new_path })))
}

pub(crate) fn snapshotter(state: &AppState, id: &str) -> Result<Arc<Snapshotter>, ApiError> {
    state
        .snapshots
        .get(id)
        .cloned()
        .ok_or_else(|| ApiError(StatusCode::NOT_FOUND, "Unknown vault".into()))
}

/// `{ mode, status, message? }`.
async fn snapshot_status(
    State(state): State<Shared>,
    UrlPath(vault_id): UrlPath<String>,
) -> Result<Json<Status>, ApiError> {
    Ok(Json(snapshotter(&state, &vault_id)?.status()))
}

/// "Snapshot now": runs at once and answers with the resulting status (200 even when it
/// is `diverged` or `error`: the snapshot ran, the status says how it went).
async fn snapshot_now(
    State(state): State<Shared>,
    UrlPath(vault_id): UrlPath<String>,
) -> Result<Json<Status>, ApiError> {
    Ok(Json(snapshotter(&state, &vault_id)?.run().await))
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
    state.emit(&vault_id, "tree", None);
    Ok(Json(json!({ "path": path, "deleted": true })))
}
