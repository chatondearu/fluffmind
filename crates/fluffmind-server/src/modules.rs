//! Built-in modules (ADR-031 § 1, PRD-050 A1a, A2a, A7a): features compiled into the binary
//! that an admin (the solo owner) allows on the instance (`[modules] enabled` of
//! `fluffmind.toml`) and a vault's owners then switch on for that vault (the entry's
//! `modules`). A new module is off until an admin enables it (Q9a); for a `network` module
//! that enable is the gate, then owners switch it per vault without an admin (Q10a).
//!
//! Off means absent: a module off for the instance, or for the vault a route names, answers its
//! routes with 404 (`require`); its switches and settings stay in the file.
//!
//! `GET /api/modules` (any account) · `PUT /api/admin/modules/{id}` `{ enabled }` (admins, the
//! solo owner) · `PUT /api/vaults/{vault}/modules/{id}` `{ enabled }` (the vault's owners).
//! Never to a device credential, never relayed to a remote vault.

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{Path as UrlPath, State};
use axum::routing::{get, put};
use axum::{Extension, Json, Router};
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::config;
use crate::server::{json_body, ApiError, AppState, Shared};
use crate::team::{self, Member};

/// Whether a module is turned on once for the instance, or per vault.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Instance,
    Vault,
}

/// The type of a settings field; the SPA picks its control from it (`SchemaForm.vue`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldType {
    String,
    Url,
    Int,
    Enum,
    Bool,
    /// Write-only: answered as `(set)`, never as a value.
    Secret,
}

/// One field of a module's settings schema; `label` and `help` are i18n keys.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Field {
    pub name: &'static str,
    #[serde(rename = "type")]
    pub kind: FieldType,
    pub required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<&'static str>,
    /// The values of an `enum` field.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    pub options: &'static [&'static str],
    pub label: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub help: Option<&'static str>,
    /// Part of a sync target's location (ADR-031 § 2.3): changing it resets the target's state.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub location: bool,
}

/// A module of the registry.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleSpec {
    pub id: &'static str,
    pub scope: Scope,
    /// It reaches the network or the host (A7a).
    pub network: bool,
    pub schema: &'static [Field],
    /// Its strings in the SPA: `<prefix>.name`, `<prefix>.description`.
    pub i18n_prefix: &'static str,
}

/// The modules of the shipped binary: `webdav` and `s3` (Q8a: only the sync modules go behind
/// the registry). A sync module also lists its backend in `sync::BACKENDS`.
pub const BUILTIN: &[&ModuleSpec] = &[&crate::sync::webdav::MODULE, &crate::sync::s3::MODULE];

/// A module for tests only (`server::Config::test_module`), never in the shipped registry: one
/// field of each type, a `network` vault module, and a route (`require`'s 404).
pub static TEST_MODULE: ModuleSpec = ModuleSpec {
    id: "test",
    scope: Scope::Vault,
    network: true,
    schema: &[
        Field {
            name: "url",
            kind: FieldType::Url,
            required: true,
            default: None,
            options: &[],
            label: "modules.test.url",
            help: None,
            location: false,
        },
        Field {
            name: "password",
            kind: FieldType::Secret,
            required: false,
            default: None,
            options: &[],
            label: "modules.test.password",
            help: None,
            location: false,
        },
    ],
    i18n_prefix: "modules.test",
};

impl AppState {
    /// The registry module `id`, if any.
    pub(crate) fn module(&self, id: &str) -> Option<&'static ModuleSpec> {
        self.registry.iter().copied().find(|m| m.id == id)
    }

    /// `[modules] enabled` as written (unknown ids included).
    pub(crate) fn modules_enabled(&self) -> Vec<String> {
        self.modules_enabled
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Module `id` is known and allowed on the instance, and, for a vault module, switched on
    /// for `vault`.
    pub(crate) fn module_on(&self, id: &str, vault: Option<&str>) -> bool {
        let Some(spec) = self.module(id) else {
            return false;
        };
        if !self.modules_enabled().iter().any(|m| m == id) {
            return false;
        }
        match (spec.scope, vault) {
            (Scope::Instance, _) => true,
            (Scope::Vault, None) => false,
            (Scope::Vault, Some(vault)) => self
                .vault_entries()
                .iter()
                .any(|e| e.id == vault && e.modules.iter().any(|m| m == id)),
        }
    }
}

/// A module route's first check: 404 while the module is off (ADR-031 § 1.4).
pub(crate) fn require(state: &AppState, id: &str, vault: Option<&str>) -> Result<(), ApiError> {
    match state.module_on(id, vault) {
        true => Ok(()),
        false => Err(ApiError::not_found("Not found")),
    }
}

pub(crate) fn routes(test_module: bool) -> Router<Shared> {
    let routes = Router::new()
        .route("/api/modules", get(list))
        .route("/api/admin/modules/{id}", put(put_instance))
        .route("/api/vaults/{vault}/modules/{id}", put(put_vault));
    match test_module {
        true => routes.route("/api/vaults/{vault}/modules/test/status", get(test_status)),
        false => routes,
    }
}

/// An admin of a team instance; the solo owner and the core's bearer token otherwise.
pub(crate) fn is_admin(state: &AppState, caller: &Option<Extension<Member>>) -> bool {
    match (&state.team, caller) {
        (Some(_), Some(Extension(m))) => m.admin,
        _ => true,
    }
}

/// `{ id, scope, network, schema, i18nPrefix, instance, vaults, sync }`: `vaults` maps each vault
/// the caller reads to whether the module is on there (a vault module only); `sync` says it is
/// a sync backend.
fn module_json(state: &AppState, spec: &ModuleSpec, caller: &Option<Extension<Member>>) -> Value {
    let mut vaults = Map::new();
    if spec.scope == Scope::Vault {
        for entry in state.vault_entries() {
            let readable = match (&state.team, caller) {
                (Some(team), Some(Extension(m))) => team.store.role(m, &entry.id).is_some(),
                _ => true,
            };
            if readable {
                let on = state.module_on(spec.id, Some(&entry.id));
                vaults.insert(entry.id, json!(on));
            }
        }
    }
    let mut body = json!(spec);
    body["instance"] = json!(state.modules_enabled().iter().any(|m| m == spec.id));
    // A sync backend: the Synchronisation tab offers it as a target kind (card sync-4).
    body["sync"] = json!(state.sync_backend(spec.id).is_some());
    body["vaults"] = Value::Object(vaults);
    body
}

/// Every module for an admin (to allow them); only those the instance allows for anyone else.
async fn list(State(state): State<Shared>, caller: Option<Extension<Member>>) -> Json<Value> {
    let admin = is_admin(&state, &caller);
    let enabled = state.modules_enabled();
    let modules: Vec<Value> = state
        .registry
        .iter()
        .filter(|m| admin || enabled.iter().any(|id| id == m.id))
        .map(|m| module_json(&state, m, &caller))
        .collect();
    Json(json!(modules))
}

fn enabled_field(body: Result<Bytes, BytesRejection>) -> Result<bool, ApiError> {
    team::optional_bool(&json_body(body)?, "enabled")?
        .ok_or_else(|| team::bad("\"enabled\" must be true or false"))
}

fn unknown() -> ApiError {
    ApiError::not_found("Unknown module")
}

/// `PUT /api/admin/modules/{id}` `{ enabled }`: the instance switch. Turning it off keeps every
/// vault's switch (turning it on again restores them).
async fn put_instance(
    State(state): State<Shared>,
    caller: Option<Extension<Member>>,
    UrlPath(id): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let dir = team::vault_config(&state)?.ok_or_else(team::not_editable)?;
    let spec = state.module(&id).ok_or_else(unknown)?;
    let on = enabled_field(body)?;
    {
        let _edit = state.config_edit();
        let text = config::config_text(dir).map_err(team::server_error)?;
        let text = config::with_instance_module(&text, &id, on).map_err(|e| team::bad(&e))?;
        let enabled = config::modules_of(&text).map_err(|e| team::bad(&e))?;
        config::save_config(dir, &text).map_err(team::server_error)?;
        *state
            .modules_enabled
            .write()
            .unwrap_or_else(|e| e.into_inner()) = enabled;
    }
    Ok(Json(module_json(&state, spec, &caller)))
}

/// `PUT /api/vaults/{vault}/modules/{id}` `{ enabled }`: the vault switch, for the vault's
/// owners, once the instance allows the module (else it is absent: 404).
async fn put_vault(
    State(state): State<Shared>,
    caller: Option<Extension<Member>>,
    UrlPath((vault, id)): UrlPath<(String, String)>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let dir = team::vault_config(&state)?.ok_or_else(team::not_editable)?;
    let spec = state.module(&id).ok_or_else(unknown)?;
    if !state.modules_enabled().iter().any(|m| m == &id) {
        return Err(unknown());
    }
    if spec.scope != Scope::Vault {
        return Err(team::bad("This module is turned on for the whole instance"));
    }
    let on = enabled_field(body)?;
    {
        let _edit = state.config_edit();
        let text = config::config_text(dir).map_err(team::server_error)?;
        let text = config::with_vault_module(&text, &vault, &id, on)
            .map_err(|e| team::bad(&e))?
            .ok_or_else(|| ApiError::not_found("Unknown vault"))?;
        team::apply(&state, dir, &text, None)?;
    }
    Ok(Json(module_json(&state, spec, &caller)))
}

/// The test module's one route (tests only).
async fn test_status(
    State(state): State<Shared>,
    UrlPath(vault): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    require(&state, TEST_MODULE.id, Some(&vault))?;
    Ok(Json(json!({ "ok": true })))
}
