//! Sync target routes (ADR-031 § 2–3, PRD-050 § UI sketch). The vault's owners configure
//! targets; writers and up read their status and conflicts, run Sync now (Q6a) and confirm a
//! paused run (Sync1b). An admin validates a target's origin only by setting its URL (Sync2a,
//! `record_origin`). A target of
//! a module that is off is absent (404); with no sync module on, the list is too. Never to a
//! device credential, never relayed to a remote vault (`server::need`, `proxied_route`).
//!
//! `GET|POST /api/vaults/{vault}/sync/targets` · `PATCH|DELETE …/targets/{id}` ·
//! `POST …/targets/{id}/run|probe|confirm` · `GET …/targets/{id}/conflicts` ·
//! `POST /api/vaults/{vault}/sync/probe` (Test connection before a save) ·
//! `GET|POST|DELETE /api/vaults/{vault}/sync/key` (the vault's `age` key, ADR-031 § 4)
//!
//! A target is `{ id, kind, mode, interval, encrypt, settings, secrets }`: `encrypt` needs the
//! vault's key; changing it re-uploads in the new form, then deletes the old copies (T1a);
//! `settings` its module's
//! non-secret fields (kept in `fluffmind.toml`), `secrets` its secret fields, accepted on write
//! only (kept in `fluffmind.db`, bound to the origin they were typed for) and answered as
//! `{ "<field>": { "set": true } }`.

use std::collections::BTreeMap;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{Path as UrlPath, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Extension, Json, Router};
use serde_json::{json, Map, Value};
use tokio::time::Instant;
use zeroize::{Zeroize, Zeroizing};

use super::engine::{self, status_json};
use super::{crypt, net, origin, settings_for, BackendError, BackendSpec};
use crate::auth::Store;
use crate::config::{self, SyncMode, SyncTarget, DEFAULT_SYNC_INTERVAL, MAX_SYNC_INTERVAL};
use crate::modules::{self, FieldType, ModuleSpec};
use crate::server::{json_body, required_str, ApiError, AppState, Shared};
use crate::team::{self, Member};

pub(crate) fn routes() -> Router<Shared> {
    let target = "/api/vaults/{vault}/sync/targets/{id}";
    Router::new()
        .route("/api/vaults/{vault}/sync/targets", get(list).post(create))
        .route("/api/vaults/{vault}/sync/probe", post(probe_unsaved))
        .route(
            "/api/vaults/{vault}/sync/key",
            get(key).post(add_key).delete(remove_key),
        )
        .route(target, patch(update).delete(remove))
        .route(&format!("{target}/run"), post(run_now))
        .route(&format!("{target}/probe"), post(probe))
        .route(&format!("{target}/confirm"), post(confirm))
        .route(&format!("{target}/conflicts"), get(conflicts))
}

fn store(state: &AppState) -> Result<&Store, ApiError> {
    state
        .store()
        .ok_or_else(|| ApiError::not_found("Not found"))
}

/// The vault's targets whose module is on; 404 when the vault has no sync module on.
fn targets_on(state: &AppState, vault: &str) -> Result<Vec<SyncTarget>, ApiError> {
    let entry = state
        .vault_entries()
        .into_iter()
        .find(|e| e.id == vault)
        .ok_or_else(|| ApiError::not_found("Not found"))?;
    let on = |kind: &str| state.sync_backend(kind).is_some() && state.module_on(kind, Some(vault));
    if !state.sync_backends.iter().any(|b| on(b.module.id)) {
        return Err(ApiError::not_found("Not found"));
    }
    Ok(entry.sync.into_iter().filter(|t| on(&t.kind)).collect())
}

fn target_json(store: &Store, vault: &str, target: &SyncTarget, spec: &BackendSpec) -> Value {
    let stored = store.sync_secrets(vault, &target.id).unwrap_or_default();
    let settings = settings_for(spec.module, target, stored, net::Rule::default());
    let secrets: Map<String, Value> = spec
        .module
        .schema
        .iter()
        .filter(|f| f.kind == FieldType::Secret)
        .map(|f| {
            let set = settings.secret(f.name).is_some();
            (f.name.to_string(), json!({ "set": set }))
        })
        .collect();
    json!({
        "id": target.id,
        "kind": target.kind,
        "mode": target.mode,
        "interval": target.interval_minutes,
        "encrypt": target.encrypt,
        "settings": target.settings,
        "secrets": secrets,
        "status": status_json(store, vault, &target.id),
    })
}

async fn list(
    State(state): State<Shared>,
    UrlPath(vault): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    let store = store(&state)?;
    let targets: Vec<Value> = targets_on(&state, &vault)?
        .iter()
        .filter_map(|t| {
            let spec = state.sync_backend(&t.kind)?;
            Some(target_json(store, &vault, t, spec))
        })
        .collect();
    Ok(Json(json!({ "targets": targets })))
}

fn bad(message: &str) -> ApiError {
    ApiError::bad_request(message)
}

/// Checks `settings` and the names of `secrets` against the module's schema: known fields,
/// their types, every required non-secret field present.
fn check_fields(
    spec: &ModuleSpec,
    settings: &BTreeMap<String, Value>,
    secrets: &Map<String, Value>,
) -> Result<(), ApiError> {
    for (name, value) in settings {
        let field = spec
            .schema
            .iter()
            .find(|f| f.name == name && f.kind != FieldType::Secret)
            .ok_or_else(|| bad(&format!("Unknown setting \"{name}\"")))?;
        let ok = match field.kind {
            FieldType::String => value.as_str().is_some_and(|s| !s.trim().is_empty()),
            FieldType::Url => value
                .as_str()
                .and_then(|s| reqwest::Url::parse(s).ok())
                .is_some_and(|u| matches!(u.scheme(), "http" | "https")),
            FieldType::Int => value.as_i64().is_some(),
            FieldType::Bool => value.is_boolean(),
            FieldType::Enum => value.as_str().is_some_and(|s| field.options.contains(&s)),
            FieldType::Secret => false,
        };
        if !ok {
            return Err(bad(&format!("\"{name}\" is not a valid {:?}", field.kind)));
        }
    }
    for (name, value) in secrets {
        let secret = spec
            .schema
            .iter()
            .any(|f| f.name == name && f.kind == FieldType::Secret);
        if !secret || !(value.is_string() || value.is_null()) {
            return Err(bad(&format!("Unknown secret \"{name}\"")));
        }
    }
    if let Some(field) = spec
        .schema
        .iter()
        .find(|f| f.required && f.kind != FieldType::Secret && !settings.contains_key(f.name))
    {
        return Err(bad(&format!("\"{}\" is required", field.name)));
    }
    Ok(())
}

fn object<'a>(body: &'a Value, field: &str) -> Result<Option<&'a Map<String, Value>>, ApiError> {
    match body.get(field) {
        None => Ok(None),
        Some(Value::Object(map)) => Ok(Some(map)),
        Some(_) => Err(bad(&format!("\"{field}\" must be an object"))),
    }
}

fn mode_field(body: &Value) -> Result<Option<SyncMode>, ApiError> {
    match body.get("mode").map(Value::as_str) {
        None => Ok(None),
        Some(Some("backup")) => Ok(Some(SyncMode::Backup)),
        Some(Some("sync")) => Ok(Some(SyncMode::Sync)),
        Some(_) => Err(bad("\"mode\" must be backup or sync")),
    }
}

fn interval_field(body: &Value) -> Result<Option<u64>, ApiError> {
    match body.get("interval") {
        None => Ok(None),
        Some(v) => v
            .as_u64()
            .filter(|n| (1..=MAX_SYNC_INTERVAL).contains(n))
            .map(Some)
            .ok_or_else(|| {
                bad(&format!(
                    "\"interval\" must be 1 to {MAX_SYNC_INTERVAL} minutes"
                ))
            }),
    }
}

fn encrypt_field(body: &Value) -> Result<Option<bool>, ApiError> {
    match body.get("encrypt") {
        None => Ok(None),
        Some(v) => v
            .as_bool()
            .map(Some)
            .ok_or_else(|| bad("\"encrypt\" must be true or false")),
    }
}

fn has_key(store: &Store, vault: &str) -> Result<bool, ApiError> {
    store
        .sync_recipient(vault)
        .map(|r| r.is_some())
        .map_err(team::server_error)
}

fn no_key() -> ApiError {
    ApiError(
        StatusCode::CONFLICT,
        "Create or import this vault's encryption key first".into(),
        Some("no-key"),
    )
}

/// Encryption turned on or off (T1a, owner 2026-12-14): the copies synced in the old form are
/// staged for deletion once re-uploaded in the new one (`engine.rs` `reform`). Only when the
/// state is the old location's and nothing else of the location changes with it (else the old
/// copies are elsewhere: a new location, nothing deleted). The caller refused a toggle while the
/// last one is not applied (409 `reform-pending`).
fn stage_reform(
    store: &Store,
    vault: &str,
    old: &SyncTarget,
    target: &SyncTarget,
    spec: &BackendSpec,
) -> Result<(), ApiError> {
    let same_place = SyncTarget {
        encrypt: old.encrypt,
        ..target.clone()
    };
    let location = super::fingerprint(spec.module, old);
    let last = store.sync_run(vault, &old.id).map_err(team::server_error)?;
    if super::fingerprint(spec.module, &same_place) != location
        || last.and_then(|run| run.location).as_deref() != Some(location.as_str())
    {
        return Ok(());
    }
    store
        .stage_reform(
            vault,
            &old.id,
            old.encrypt,
            &super::fingerprint(spec.module, target),
        )
        .map(|_| ())
        .map_err(team::server_error)
}

/// Writes `target` into the vault's entry (added or replaced) and serves the new list at once
/// (`team::apply` checks it: one two-way source, B3a).
fn save_target(state: &Shared, vault: &str, target: &SyncTarget) -> Result<(), ApiError> {
    let dir = team::vault_config(state)?.ok_or_else(team::not_editable)?;
    let _edit = state.config_edit();
    let text = config::config_text(dir).map_err(team::server_error)?;
    let text = config::with_sync_target(&text, vault, target)
        .map_err(|e| bad(&e))?
        .ok_or_else(|| ApiError::not_found("Unknown vault"))?;
    team::apply(state, dir, &text, None)
}

/// Stores each secret typed now (`null` or `""` removes it) for `origin`.
fn save_secrets(
    store: &Store,
    vault: &str,
    target: &str,
    secrets: Option<&Map<String, Value>>,
    origin: &str,
) -> Result<(), ApiError> {
    for (field, value) in secrets.into_iter().flatten() {
        match value.as_str().filter(|s| !s.is_empty()) {
            Some(secret) => store.set_sync_secret(vault, target, (field, secret, origin)),
            None => store.drop_sync_secrets(vault, target, Some(field), None),
        }
        .map_err(team::server_error)?;
    }
    Ok(())
}

/// The origin rule `target` is saved under (ADR-031 § 3): an admin's (the solo owner's) save is
/// open; a non-admin's takes the strict rule for a new origin and keeps the recorded one for an
/// unchanged origin. Its URLs must pass it (else 400).
fn saved_rule(
    state: &AppState,
    store: &Store,
    (vault, target): (&str, &SyncTarget),
    spec: &BackendSpec,
    old_origin: Option<&str>,
    admin: bool,
) -> Result<(), ApiError> {
    let origin = origin(spec.module, &target.settings);
    let rule = match !admin && old_origin == Some(origin.as_str()) {
        true => net::rule_for(state, store, vault, &target.id, &origin),
        false => net::caller_rule(state, admin),
    };
    net::check_target(spec.module, target, &rule).map_err(|e| bad(&e))
}

/// Whether a save changes one of the target's `url` fields.
fn urls_changed(spec: &BackendSpec, old: &SyncTarget, new: &SyncTarget) -> bool {
    spec.module
        .schema
        .iter()
        .filter(|f| f.kind == FieldType::Url)
        .any(|f| old.settings.get(f.name) != new.settings.get(f.name))
}

/// Records who saved `target`'s origin (Sync2, 2026-12-14): admin-validated only when an admin
/// sets the URL itself; a non-admin's new origin is recorded strict; any other save (an admin
/// changing the interval, a non-admin a path on the same origin) leaves the record as it is.
fn record_origin(
    store: &Store,
    vault: &str,
    target: &str,
    (origin, old_origin): (&str, Option<&str>),
    (admin, urls_changed): (bool, bool),
) -> Result<(), ApiError> {
    let validated = admin && urls_changed;
    if !validated && old_origin == Some(origin) {
        return Ok(());
    }
    store
        .set_sync_origin(vault, target, origin, validated)
        .map_err(team::server_error)
}

/// `POST …/sync/targets` `{ id, kind, mode, interval?, settings?, secrets? }` (owners).
async fn create(
    State(state): State<Shared>,
    caller: Option<Extension<Member>>,
    UrlPath(vault): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let store = store(&state)?;
    targets_on(&state, &vault)?;
    let body = json_body(body)?;
    let id = required_str(&body, "id")?.trim().to_string();
    let kind = required_str(&body, "kind")?.trim().to_string();
    let spec = state
        .sync_backend(&kind)
        .filter(|_| state.module_on(&kind, Some(&vault)))
        .ok_or_else(|| ApiError::not_found("Unknown sync module"))?;
    if !config::is_valid_id(&id) {
        return Err(bad(
            "\"id\" must use letters, digits, \".\", \"_\" or \"-\"",
        ));
    }
    let mode = mode_field(&body)?.ok_or_else(|| bad("\"mode\" must be backup or sync"))?;
    let settings: BTreeMap<String, Value> = object(&body, "settings")?
        .map(|m| m.clone().into_iter().collect())
        .unwrap_or_default();
    let secrets = object(&body, "secrets")?;
    check_fields(spec.module, &settings, secrets.unwrap_or(&Map::new()))?;
    let exists = state
        .vault_entries()
        .iter()
        .any(|e| e.id == vault && e.sync.iter().any(|t| t.id == id));
    if exists {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "A sync target with that id exists",
        ));
    }
    let target = SyncTarget {
        id: id.clone(),
        kind,
        mode,
        interval_minutes: interval_field(&body)?.unwrap_or(DEFAULT_SYNC_INTERVAL),
        encrypt: encrypt_field(&body)?.unwrap_or(false),
        settings,
    };
    if target.encrypt && !has_key(store, &vault)? {
        return Err(no_key());
    }
    let admin = modules::is_admin(&state, &caller);
    saved_rule(&state, store, (&vault, &target), spec, None, admin)?;
    // Secrets of an earlier target of that id never carry over.
    store
        .forget_sync_target(&vault, &id)
        .map_err(team::server_error)?;
    save_target(&state, &vault, &target)?;
    let origin = origin(spec.module, &target.settings);
    record_origin(store, &vault, &id, (&origin, None), (admin, true))?;
    save_secrets(store, &vault, &id, secrets, &origin)?;
    Ok((
        StatusCode::CREATED,
        Json(target_json(store, &vault, &target, spec)),
    )
        .into_response())
}

/// `PATCH …/targets/{id}` `{ mode?, interval?, settings?, secrets? }` (owners): `settings` are
/// merged (`null` removes one). A new origin drops the secrets typed for the old one: they are
/// asked again (ADR-031 § 3).
async fn update(
    State(state): State<Shared>,
    caller: Option<Extension<Member>>,
    UrlPath((vault, id)): UrlPath<(String, String)>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let store = store(&state)?;
    let (_, old, spec) = engine::find(&state, &vault, &id)?;
    let body = json_body(body)?;
    let mut target = old.clone();
    if let Some(mode) = mode_field(&body)? {
        target.mode = mode;
    }
    if let Some(interval) = interval_field(&body)? {
        target.interval_minutes = interval;
    }
    if let Some(encrypt) = encrypt_field(&body)? {
        target.encrypt = encrypt;
    }
    if target.encrypt && !old.encrypt && !has_key(store, &vault)? {
        return Err(no_key());
    }
    for (name, value) in object(&body, "settings")?.into_iter().flatten() {
        match value {
            Value::Null => target.settings.remove(name),
            value => target.settings.insert(name.clone(), value.clone()),
        };
    }
    let secrets = object(&body, "secrets")?;
    check_fields(
        spec.module,
        &target.settings,
        secrets.unwrap_or(&Map::new()),
    )?;
    let admin = modules::is_admin(&state, &caller);
    let old_origin = origin(spec.module, &old.settings);
    saved_rule(
        &state,
        store,
        (&vault, &target),
        spec,
        Some(&old_origin),
        admin,
    )?;
    if target.encrypt != old.encrypt {
        // T1a: held while no run of this target is going, so the state staged is its last.
        let slot = state.syncs.slot(&vault, &id, engine::interval(&old));
        let _running = slot.running.lock().await;
        // No run since the last change (its location is not the saved one): undoing it drops
        // what it staged, and the state is still the location's it goes back to.
        // Rows are keyed by location and a run drops any other location's, so staging before
        // the save and undoing after it leave nothing wrong behind when the other step fails.
        let last = store.sync_run(&vault, &id).map_err(team::server_error)?;
        let staged = super::fingerprint(spec.module, &old);
        let pending = store
            .reform(&vault, &id, &staged)
            .map_err(team::server_error)?;
        if last.and_then(|run| run.location).as_deref() != Some(staged.as_str()) {
            save_target(&state, &vault, &target)?;
            store
                .drop_reform(&vault, &id, &staged)
                .map_err(team::server_error)?;
        } else if pending.iter().any(|(.., left)| !left) {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "The last change of encryption is not applied yet: run this target first".into(),
                Some("reform-pending"),
            ));
        } else {
            stage_reform(store, &vault, &old, &target, spec)?;
            save_target(&state, &vault, &target)?;
        }
    } else if target != old {
        save_target(&state, &vault, &target)?;
    }
    let origin = origin(spec.module, &target.settings);
    let changed = urls_changed(spec, &old, &target);
    record_origin(
        store,
        &vault,
        &id,
        (&origin, Some(&old_origin)),
        (admin, changed),
    )?;
    save_secrets(store, &vault, &id, secrets, &origin)?;
    store
        .drop_sync_secrets(&vault, &id, None, Some(&origin))
        .map_err(team::server_error)?;
    // New settings or credentials: a stopped target may run again, at once.
    let slot = state.syncs.slot(&vault, &id, engine::interval(&target));
    slot.timing()
        .reset(Instant::now(), engine::interval(&target));
    slot.wake.notify_one();
    Ok(Json(target_json(store, &vault, &target, spec)))
}

/// `DELETE …/targets/{id}` (owners): the entry goes from `fluffmind.toml`, its state, last run
/// and credentials from `fluffmind.db`. The files on both sides stay.
async fn remove(
    State(state): State<Shared>,
    UrlPath((vault, id)): UrlPath<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    let store = store(&state)?;
    engine::find(&state, &vault, &id)?;
    {
        let dir = team::vault_config(&state)?.ok_or_else(team::not_editable)?;
        let _edit = state.config_edit();
        let text = config::config_text(dir).map_err(team::server_error)?;
        let text = config::without_sync_target(&text, &vault, &id)
            .map_err(|e| bad(&e))?
            .ok_or_else(|| ApiError::not_found("Unknown sync target"))?;
        team::apply(&state, dir, &text, None)?;
    }
    store
        .forget_sync_target(&vault, &id)
        .map_err(team::server_error)?;
    state.syncs.remove(&vault, &id);
    Ok(Json(json!({ "id": id, "deleted": true })))
}

fn outcome_json(outcome: &engine::Outcome) -> Value {
    let mut body = json!({ "status": outcome.status, "summary": outcome.summary });
    if let Some(error) = &outcome.error {
        body["error"] = json!(error);
    }
    body
}

/// 429 with `Retry-After` (whole seconds, at least 1).
fn too_soon(wait: Duration) -> Response {
    let seconds = wait.as_secs() + 1;
    (
        StatusCode::TOO_MANY_REQUESTS,
        [(header::RETRY_AFTER, seconds.to_string())],
        Json(json!({ "error": "This target ran a moment ago: try again shortly", "retryAfter": seconds })),
    )
        .into_response()
}

/// `POST …/run`: Sync now (writers and up), at most once per 10 s per target; answers how the
/// run ended (200 whatever the status).
async fn run_now(
    State(state): State<Shared>,
    UrlPath((vault, id)): UrlPath<(String, String)>,
) -> Result<Response, ApiError> {
    let (_, target, _) = engine::find(&state, &vault, &id)?;
    let slot = state.syncs.slot(&vault, &id, engine::interval(&target));
    let manual = slot.timing().manual(Instant::now());
    if let Err(wait) = manual {
        return Ok(too_soon(wait));
    }
    let outcome = engine::run(&state, &vault, &id, None).await?;
    Ok(Json(outcome_json(&outcome)).into_response())
}

/// How long a dry run or a paused plan may be confirmed.
const CONFIRM_FOR: i64 = 3600;

/// `POST …/confirm` `{ plan }` (writers, like run: Sync1 2026-12-14): runs past the first-run
/// dry run or the mass-delete guard for the plan the caller was shown only (`summary.planId` of
/// the last run, `dry-run` or `paused`, at most an hour old; else 409). A run that now plans otherwise stops again with the
/// new plan (`planChanged`).
async fn confirm(
    State(state): State<Shared>,
    UrlPath((vault, id)): UrlPath<(String, String)>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let store = store(&state)?;
    engine::find(&state, &vault, &id)?;
    let body = json_body(body)?;
    let plan = required_str(&body, "plan")?.to_string();
    let stale = || {
        ApiError::new(
            StatusCode::CONFLICT,
            "Nothing waits for this confirm any more: run the target again",
        )
    };
    let last = store
        .sync_run(&vault, &id)
        .map_err(team::server_error)?
        .ok_or_else(stale)?;
    let fresh = last
        .finished_at
        .is_some_and(|at| engine::unix_now() - at <= CONFIRM_FOR);
    let waiting = matches!(last.status.as_str(), "dry-run" | "paused");
    if !waiting || !fresh || last.summary["planId"].as_str() != Some(plan.as_str()) {
        return Err(stale());
    }
    let outcome = engine::run(&state, &vault, &id, Some(&plan)).await?;
    Ok(Json(outcome_json(&outcome)))
}

/// `POST …/probe` (owners), "Test connection": `{ ok, status?, error? }`.
async fn probe(
    State(state): State<Shared>,
    UrlPath((vault, id)): UrlPath<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    let store = store(&state)?;
    let (_, target, spec) = engine::find(&state, &vault, &id)?;
    let origin = origin(spec.module, &target.settings);
    let rule = net::rule_for(&state, store, &vault, &id, &origin);
    let stored = store
        .sync_secrets(&vault, &id)
        .map_err(team::server_error)?;
    Ok(Json(probe_with(spec, &target, stored, rule).await))
}

/// `POST …/sync/probe` `{ kind, settings?, secrets?, target? }` (owners): Test connection before
/// a save (card sync-4). Probes the settings as given with the secrets typed now and, for
/// `target` (a saved target being edited), its stored secrets of the same origin. Nothing is
/// saved; the answer is `probe`'s, secrets never in it.
async fn probe_unsaved(
    State(state): State<Shared>,
    caller: Option<Extension<Member>>,
    UrlPath(vault): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let store = store(&state)?;
    targets_on(&state, &vault)?;
    let body = json_body(body)?;
    let kind = required_str(&body, "kind")?.trim().to_string();
    let spec = state
        .sync_backend(&kind)
        .filter(|_| state.module_on(&kind, Some(&vault)))
        .ok_or_else(|| ApiError::not_found("Unknown sync module"))?;
    let settings: BTreeMap<String, Value> = object(&body, "settings")?
        .map(|m| m.clone().into_iter().collect())
        .unwrap_or_default();
    let secrets = object(&body, "secrets")?;
    check_fields(spec.module, &settings, secrets.unwrap_or(&Map::new()))?;
    let saved = match body.get("target") {
        None | Some(Value::Null) => None,
        Some(Value::String(id)) => Some(engine::find(&state, &vault, id)?.1),
        Some(_) => return Err(bad("\"target\" must be a target id")),
    };
    if saved.as_ref().is_some_and(|t| t.kind != kind) {
        return Err(bad("\"kind\" is not the target's"));
    }
    let target = SyncTarget {
        id: saved.as_ref().map(|t| t.id.clone()).unwrap_or_default(),
        kind,
        mode: SyncMode::Backup,
        interval_minutes: DEFAULT_SYNC_INTERVAL,
        encrypt: false,
        settings,
    };
    let here = origin(spec.module, &target.settings);
    // The rule a save would apply (`saved_rule`): a non-admin keeps the recorded rule only for
    // an unchanged origin.
    let admin = modules::is_admin(&state, &caller);
    let rule = match &saved {
        Some(t) if !admin && origin(spec.module, &t.settings) == here => {
            net::rule_for(&state, store, &vault, &t.id, &here)
        }
        _ => net::caller_rule(&state, admin),
    };
    let mut stored = match &saved {
        Some(t) => store
            .sync_secrets(&vault, &t.id)
            .map_err(team::server_error)?,
        None => Vec::new(),
    };
    for (field, value) in secrets.into_iter().flatten() {
        stored.retain(|(f, _, _)| f != field);
        if let Some(secret) = value.as_str().filter(|s| !s.is_empty()) {
            stored.push((field.clone(), secret.to_string(), here.clone()));
        }
    }
    Ok(Json(probe_with(spec, &target, stored, rule).await))
}

/// Probes `target` with `stored` secrets (only those of its origin apply) under `rule`:
/// `{ ok, status?, error? }`, the error redacted.
async fn probe_with(
    spec: &BackendSpec,
    target: &SyncTarget,
    stored: Vec<(String, String, String)>,
    rule: net::Rule,
) -> Value {
    let checked = net::check_target(spec.module, target, &rule);
    let settings = settings_for(spec.module, target, stored, rule);
    let failed = |status: &str, error: String| {
        let error = super::redact(&error, &settings);
        json!({ "ok": false, "status": status, "error": error })
    };
    if let Err(e) = checked {
        return failed("error", e);
    }
    let backend = match (spec.build)(&settings) {
        Ok(backend) => backend,
        Err(e) => return failed("error", e),
    };
    match backend.probe().await {
        Ok(()) => json!({ "ok": true }),
        Err(BackendError::SignedOut(m)) => failed("signed-out", m),
        Err(BackendError::Forbidden(m)) => failed("forbidden", m),
        Err(e) => failed("error", e.to_string()),
    }
}

/// `GET …/sync/key` (writers and up): `{ set, recipient? }`, the public half only.
async fn key(
    State(state): State<Shared>,
    UrlPath(vault): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    let store = store(&state)?;
    targets_on(&state, &vault)?;
    let recipient = store.sync_recipient(&vault).map_err(team::server_error)?;
    Ok(Json(match recipient {
        Some(recipient) => json!({ "set": true, "recipient": recipient }),
        None => json!({ "set": false }),
    }))
}

/// `POST …/sync/key` `{ identity? }` (owners): the vault's `age` identity (O1a), once. Without
/// `identity` one is generated and answered this one time (`{ identity, recipient }`, Q5a);
/// with it, a key exported elsewhere is imported (`{ recipient }`; 400 when it is not an X25519
/// identity). 409 while the vault has one: a key is never replaced.
async fn add_key(
    State(state): State<Shared>,
    UrlPath(vault): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let store = store(&state)?;
    targets_on(&state, &vault)?;
    let mut body = secret_body(body)?;
    let (secret, recipient, generated) = match body.get_mut("identity").map(Value::take) {
        None | Some(Value::Null) => {
            let (secret, recipient) = crypt::generate();
            (secret, recipient, true)
        }
        Some(Value::String(pasted)) => {
            let pasted = Zeroizing::new(pasted);
            let recipient = crypt::recipient_of(&pasted)
                .ok_or_else(|| bad("This is not an age key (AGE-SECRET-KEY-1…)"))?;
            (Zeroizing::new(pasted.trim().to_string()), recipient, false)
        }
        Some(_) => return Err(bad("\"identity\" must be a string")),
    };
    let added = store
        .add_sync_identity(&vault, &secret, &recipient)
        .map_err(team::server_error)?;
    if !added {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "This vault already has an encryption key".into(),
            Some("key-exists"),
        ));
    }
    let mut answer = json!({ "set": true, "recipient": recipient });
    if generated {
        answer["identity"] = json!(secret.as_str());
    }
    Ok((StatusCode::CREATED, Json(answer)).into_response())
}

/// `json_body` for a body holding a secret: the request bytes are wiped once parsed when this
/// handler holds the only reference to them (best effort: a shared buffer is left to its owner;
/// the parsed string is the caller's to wipe).
fn secret_body(body: Result<Bytes, BytesRejection>) -> Result<Value, ApiError> {
    let raw = body.map_err(|e| ApiError(e.status(), e.body_text(), None))?;
    let mut raw = match raw.try_into_mut() {
        Ok(raw) => raw,
        Err(shared) => return json_body(Ok(shared)),
    };
    let parsed = if raw.iter().all(u8::is_ascii_whitespace) {
        Ok(json!({}))
    } else {
        serde_json::from_slice(&raw).map_err(|_| ApiError::bad_request("Invalid JSON body"))
    };
    raw.as_mut().zeroize();
    parsed
}

/// `DELETE …/sync/key` (owners): only while no target of the vault encrypts (409 otherwise), so
/// a second device that generated a key by mistake can import the right one.
async fn remove_key(
    State(state): State<Shared>,
    UrlPath(vault): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    let store = store(&state)?;
    targets_on(&state, &vault)?;
    let used = state
        .vault_entries()
        .iter()
        .any(|e| e.id == vault && e.sync.iter().any(|t| t.encrypt));
    if used {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "A target of this vault encrypts with this key".into(),
            Some("key-in-use"),
        ));
    }
    let deleted = store
        .drop_sync_identity(&vault)
        .map_err(team::server_error)?;
    if !deleted {
        return Err(ApiError::not_found("This vault has no encryption key"));
    }
    Ok(Json(json!({ "set": false })))
}

/// `GET …/conflicts` (writers and up): `{ conflicts: [{ path, copy, at }] }`, the conflict
/// copies still in the vault (one the user merged and removed leaves the list).
async fn conflicts(
    State(state): State<Shared>,
    UrlPath((vault, id)): UrlPath<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    let store = store(&state)?;
    engine::find(&state, &vault, &id)?;
    let vault_files = crate::server::vault(&state, &vault)?;
    let all = store
        .sync_run(&vault, &id)
        .map_err(team::server_error)?
        .map(|run| run.conflicts)
        .unwrap_or_default();
    let mut kept = Vec::with_capacity(all.len());
    for conflict in &all {
        let copy = conflict["copy"].as_str().unwrap_or_default();
        if vault_files.sync_exists(copy).await {
            kept.push(conflict.clone());
        }
    }
    if kept.len() != all.len() {
        store
            .set_sync_conflicts(&vault, &id, &kept)
            .map_err(team::server_error)?;
    }
    Ok(Json(json!({ "conflicts": kept })))
}
