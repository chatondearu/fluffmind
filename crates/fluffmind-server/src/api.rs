//! The front door's `/api/*` (PLAN-043 R4a): the routes the SPA calls, with the request and
//! answer shapes of the former Node server, on the vault named by `?vault=<id>` (PRD-044
//! UI-3, the vault switcher), else the first configured vault (in team mode, the first one
//! the member can read). There is no Git on the save path, so `committed` and `pushed` are
//! always false. Any other `/api/*` request is a 404.

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{FromRequestParts, Path as UrlPath, Query, Request, State};
use axum::http::request::Parts;
use axum::http::Method;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Extension, Json, Router};
use serde_json::{json, Value};
use tokio_stream::wrappers::errors::BroadcastStreamRecvError;
use tokio_stream::{Stream, StreamExt};

use crate::parser::frontmatter_text;
use crate::server::{
    delivery, json_body, move_item, permanent, required_str, ticks, ApiError, AppState, Delivery,
    Shared, SoloSession, UiVault,
};
use crate::snapshot::Actor;
use crate::team::Member;
use crate::vault::{content_hash, Save, Vault};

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
        .route("/api/search", get(search))
        .route("/api/daily-template", get(daily_template))
        .route("/api/sync-status", get(sync_status))
        .route("/api/sync/snapshot", post(snapshot_now))
        .route("/api/events", get(events))
}

/// The vault the UI edits: the one the gate authorized for a team member (`UiVault`), else
/// the one the call names (`?vault=`), else the first one configured (`--vault` = `default`).
pub(crate) struct Ui(pub(crate) String, pub(crate) Arc<Vault>);

impl FromRequestParts<Shared> for Ui {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &Shared) -> Result<Self, ApiError> {
        let id = match parts.extensions.get::<UiVault>() {
            Some(ui) => ui.0.clone(),
            None => match crate::server::requested_vault(&parts.uri) {
                Some(id) => id,
                None => state
                    .first_vault()
                    .ok_or_else(|| ApiError::not_found("No vault configured"))?,
            },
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
    let (notes, folders) = vault.list_tagged().await?;
    // `tags`: the body's `#tags` (PRD-044 decision 9), UI only; the core list keeps Node's shape.
    let notes: Vec<Value> = notes
        .into_iter()
        .map(|(note, tags)| {
            let mut item = json!(note);
            item["tags"] = json!(tags);
            item
        })
        .collect();
    Ok(Json(json!({ "notes": notes, "folders": folders })))
}

async fn read_note(
    Ui(_, vault): Ui,
    UrlPath(id): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    let read = vault.read_note(&id).await?;
    let hash = read.content_hash.clone();
    let text = read.frontmatter_text.clone();
    let mut body = json!(read);
    // The editor names it on its first save: a change made on disk since is a 409.
    body["note"]["contentHash"] = json!(hash);
    // Markdown mode shows the frontmatter as written (PRD-049 D17).
    body["note"]["frontmatterText"] = json!(text);
    Ok(Json(body))
}

/// `{ content, frontmatter?, frontmatterText?, expectedContentHash? }`, checked as Node checks
/// it; `frontmatterText` (Markdown mode) excludes `frontmatter`.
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
    let frontmatter_text = match body.get("frontmatterText") {
        None => None,
        Some(Value::String(text)) if frontmatter.is_none() => Some(text.as_str()),
        Some(_) => {
            return Err(ApiError::bad_request(
                "\"frontmatterText\" must be a string, without \"frontmatter\"",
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
        frontmatter_text,
        expected_hash: expected,
        create_only,
    })
}

async fn save(
    state: &AppState,
    actor: &Actor,
    ui: Ui,
    id: &str,
    body: &Value,
    create_only: bool,
) -> Result<Json<Value>, ApiError> {
    let Ui(vault_id, vault) = ui;
    let (created, raw) = vault
        .save_note(id, save_fields(body, create_only)?, actor)
        .await?;
    state.emit(
        actor,
        &vault_id,
        if created { "created" } else { "changed" },
        Some(id),
    );
    // The frontmatter written (a property edit patches it): Markdown mode shows it next.
    Ok(written(json!({
        "contentHash": content_hash(&raw),
        "frontmatterText": frontmatter_text(&raw),
    })))
}

/// Creates a note; an existing id is a 409 (updates go through `PUT`).
async fn create_note(
    State(state): State<Shared>,
    Extension(actor): Extension<Actor>,
    ui: Ui,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let body = json_body(body)?;
    let id = required_str(&body, "id")?.trim().to_string();
    save(&state, &actor, ui, &id, &body, true).await
}

async fn save_note(
    State(state): State<Shared>,
    Extension(actor): Extension<Actor>,
    ui: Ui,
    UrlPath(id): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    save(&state, &actor, ui, &id, &json_body(body)?, false).await
}

/// `{ newId }`, or `{ folder }` to move the note under that folder with its own name.
async fn rename_note(
    State(state): State<Shared>,
    Extension(actor): Extension<Actor>,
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
    let paths = (id.as_str(), target.as_str());
    let (target, links) =
        move_item(&state, (&vault_id, vault), paths, false, &actor, false).await?;
    Ok(written(json!({ "id": target, "links": links.answer() })))
}

async fn delete_note(
    State(state): State<Shared>,
    Extension(actor): Extension<Actor>,
    Ui(vault_id, vault): Ui,
    UrlPath(id): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    if vault.delete_note(&id, &actor, permanent(body)?).await? {
        state.pins_moved(&vault_id, &id, None, false);
        state.emit(&actor, &vault_id, "deleted", Some(&id));
        state.emit_trash(&vault_id);
    }
    Ok(written(json!({})))
}

async fn create_folder(
    State(state): State<Shared>,
    Extension(actor): Extension<Actor>,
    Ui(vault_id, vault): Ui,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let body = json_body(body)?;
    let path = folder_path(body.get("path").and_then(Value::as_str).unwrap_or(""));
    if path.is_empty() {
        return Err(ApiError::bad_request("Folder path is required."));
    }
    vault.create_folder(path).await?;
    state.emit_folder(&actor, &vault_id, path);
    Ok(Json(json!({ "path": path })))
}

async fn rename_folder(
    State(state): State<Shared>,
    Extension(actor): Extension<Actor>,
    Ui(vault_id, vault): Ui,
    UrlPath(path): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let body = json_body(body)?;
    let new_path = folder_path(body.get("newPath").and_then(Value::as_str).unwrap_or(""));
    if new_path.is_empty() {
        return Err(ApiError::bad_request("Missing \"newPath\" in request body"));
    }
    let from = folder_path(&path);
    let paths = (from, new_path);
    let (new_path, links) =
        move_item(&state, (&vault_id, vault), paths, true, &actor, false).await?;
    Ok(written(
        json!({ "path": new_path, "links": links.answer() }),
    ))
}

async fn delete_folder(
    State(state): State<Shared>,
    Extension(actor): Extension<Actor>,
    Ui(vault_id, vault): Ui,
    UrlPath(path): UrlPath<String>,
    Query(params): Query<HashMap<String, String>>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let recursive = params
        .get("recursive")
        .is_some_and(|v| v == "1" || v == "true");
    vault
        .delete_folder(folder_path(&path), recursive, &actor, permanent(body)?)
        .await?;
    state.pins_moved(&vault_id, folder_path(&path), None, true);
    state.emit_folder(&actor, &vault_id, folder_path(&path));
    state.emit_trash(&vault_id);
    Ok(written(json!({})))
}

async fn graph(Ui(_, vault): Ui) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(vault.graph().await?)))
}

/// A search query longer than this is cut: a title or a phrase is far shorter, and the body
/// scan costs grow with the query.
const MAX_QUERY_CHARS: usize = 200;

/// `[{ id, title, snippet? }]` (PRD-044 UI-4, the command palette): title, id and body
/// matches, `limit` defaulting to 20.
async fn search(
    Ui(_, vault): Ui,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<Value>, ApiError> {
    let query: String = params
        .get("q")
        .map_or(String::new(), |q| q.chars().take(MAX_QUERY_CHARS).collect());
    let limit = params
        .get("limit")
        .and_then(|l| l.trim().parse().ok())
        .unwrap_or(20);
    Ok(Json(json!(vault.find(query, limit).await?)))
}

/// `{ template }`: the vault's Foam daily-note template as written, or null (PRD-044 UI-5,
/// "Today's note"; the SPA fills in its variables).
async fn daily_template(Ui(_, vault): Ui) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!({ "template": vault.daily_template().await? })))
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
) -> Result<Response, ApiError> {
    let snapshotter = crate::server::snapshotter(&state, &vault_id)?;
    if let Err(wait) = snapshotter.manual_slot(crate::snapshot::Manual::Snapshot) {
        return Ok(crate::github::too_soon(wait));
    }
    let snapshot = snapshotter.run().await;
    Ok(Json(json!({ "snapshot": snapshot })).into_response())
}

/// The UI vault's changes as Server-Sent Events in Node's `vault-invalidate` shape (the
/// SPA's `useVaultInvalidate`); a lagged subscriber gets one `index` event. A team member's
/// stream ends with their session and skips the vault once they lose access
/// (`server::delivery`).
async fn events(
    State(state): State<Shared>,
    Ui(vault_id, _): Ui,
    member: Option<Extension<Member>>,
    solo: Option<Extension<SoloSession>>,
) -> Sse<impl Stream<Item = Result<Event, axum::Error>>> {
    let member = member.map(|m| m.0);
    let solo = solo.map(|s| s.0);
    let stream = ticks(&state)
        .map(move |item| {
            let mut event = json!({ "type": "vault-invalidate", "workspaceId": vault_id });
            // Made through the agent API (card A10).
            let agent = matches!(&item, Some(Ok(change)) if change.agent);
            match item {
                // A session ended somewhere: is it this one?
                None => match delivery(&state, member.as_ref(), solo.as_ref(), None) {
                    Delivery::End => return None,
                    _ => return Some(None),
                },
                Some(Ok(change)) if change.vault != vault_id => return Some(None),
                Some(Ok(change)) => {
                    match delivery(&state, member.as_ref(), solo.as_ref(), Some(&vault_id)) {
                        Delivery::Send => {}
                        Delivery::Skip => return Some(None),
                        Delivery::End => return None,
                    }
                    match change.id {
                        // A note or folder moved (ADR-028 § 7): tabs and panes follow it.
                        Some(path) if change.change == "moved" => {
                            event["reason"] = "moved".into();
                            event["path"] = path.into();
                            event["to"] = change.to.into();
                            event["folder"] = change.folder.into();
                        }
                        // An upload or delete (ADR-026): the SPA refreshes its file list.
                        Some(path) if change.change == "attachment" => {
                            event["reason"] = "attachment".into();
                            event["path"] = path.into();
                        }
                        // An HTML page saved (PRD-051 edit): the SPA refreshes its page list.
                        Some(path) if change.change == "page" => {
                            event["reason"] = "page".into();
                            event["path"] = path.into();
                        }
                        // A sync target's status changed (ADR-031 § 2): `target` is its id.
                        Some(target) if change.change == "sync" => {
                            event["reason"] = "sync".into();
                            event["target"] = target.into();
                        }
                        Some(id) => {
                            event["reason"] = "note-write".into();
                            event["noteId"] = id.into();
                        }
                        // A snapshot ran: its status may have changed.
                        None if change.change == "snapshot" => event["reason"] = "snapshot".into(),
                        None if change.change == "trash" => event["reason"] = "trash".into(),
                        None => event["reason"] = "index".into(),
                    }
                }
                Some(Err(BroadcastStreamRecvError::Lagged(_))) => event["reason"] = "index".into(),
            }
            if agent {
                event["agent"] = true.into();
            }
            Some(Some(Event::default().json_data(event)))
        })
        .take_while(Option::is_some)
        .filter_map(|item| item.flatten());
    Sse::new(stream).keep_alive(KeepAlive::default())
}

/// Unrouted requests (and wrong methods): `/api/*` 404, a `GET` elsewhere to the SPA
/// (except the core's own `/core/` and `/health`), the rest 404.
pub(crate) async fn fallback(State(state): State<Shared>, request: Request) -> Response {
    let path = request.uri().path();
    let is_api = path == "/api" || path.starts_with("/api/");
    let is_read = matches!(*request.method(), Method::GET | Method::HEAD);
    if !is_api && is_read && !path.starts_with("/core/") && path != "/health" {
        let user_agent = request
            .headers()
            .get(axum::http::header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        return crate::spa::serve(state.spa_dir.as_deref(), path, &user_agent).await;
    }
    ApiError::not_found("Not found").into_response()
}
