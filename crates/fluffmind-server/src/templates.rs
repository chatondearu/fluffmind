//! The templates of a vault (PRD-049 § 9 D12; card `templates-2-new-from-template`): the `.md`
//! files under its templates folder (`VaultEntry::templates_folder`), listed at
//! `GET /api/vaults/{vault}/templates/files` and read as written at
//! `GET …/templates/files/{*path}`, both with the `read` role.
//!
//! The notes API cannot serve them: a template may hold an unquoted variable in its
//! frontmatter (`date: {{date}}`), which the index refuses, and a note's frontmatter comes back
//! parsed.

use axum::extract::{Path as UrlPath, State};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::server::{vault, ApiError, Shared};

pub(crate) fn routes() -> Router<Shared> {
    Router::new()
        .route("/api/vaults/{vault}/templates/files", get(list))
        .route("/api/vaults/{vault}/templates/files/{*path}", get(read))
}

fn folder(state: &Shared, id: &str) -> Result<String, ApiError> {
    state
        .vault_entries()
        .into_iter()
        .find(|e| e.id == id)
        .map(|e| e.templates_folder())
        .ok_or_else(|| ApiError::not_found("Unknown vault"))
}

/// `{ templates: [{ path, size }] }`, sorted by path.
async fn list(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    let files = vault(&state, &id)?
        .template_files(&folder(&state, &id)?)
        .await?;
    let templates: Vec<Value> = files
        .into_iter()
        .map(|(path, size)| json!({ "path": path, "size": size }))
        .collect();
    Ok(Json(json!({ "templates": templates })))
}

/// `{ path, text }`: the file's text, variables and frontmatter untouched.
async fn read(
    State(state): State<Shared>,
    UrlPath((id, path)): UrlPath<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    let text = vault(&state, &id)?
        .template_file(&folder(&state, &id)?, &path)
        .await?;
    Ok(Json(json!({ "path": path, "text": text })))
}
