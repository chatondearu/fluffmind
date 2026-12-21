//! The trash (ADR-036 § 6, 7, 9): every delete keeps its files' bytes in `history.db` before
//! anything is removed, one entry per delete. The vault does the file work (`vault.rs`); this is
//! the store's side and the routes.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};

use super::{collect_blobs, hash, now, sink, who, Sink, Store, VaultCtx, PAGE};
use crate::api::Ui;
use crate::attachments::{safe_headers, sniff, type_of_name};
use crate::server::{json_body, ApiError, AppState, Shared};
use crate::snapshot::{Actor, Author};
use crate::vault::{Vault, VaultError};

/// The most bytes one delete keeps (PRD-054 H2 a).
pub(crate) const TRASH_CAP: u64 = 512 * 1024 * 1024;

pub(crate) fn too_large() -> VaultError {
    VaultError::Refused(
        413,
        "too-large-for-trash",
        "Too large for Recently deleted: it can only be deleted permanently".into(),
    )
}

fn missing() -> VaultError {
    VaultError::NotFound("Not found in Recently deleted".into())
}

/// One delete about to happen.
pub(crate) struct Capture {
    /// `note`, `folder`, `attachment` or `file`.
    pub(crate) kind: &'static str,
    /// The deleted file or folder, vault-relative.
    pub(crate) path: String,
    /// The files it holds, with their kind (`note`, `attachment`, `marker`, `file`).
    pub(crate) files: Vec<(String, &'static str)>,
    pub(crate) actor: Actor,
    /// The sync target whose delete this is.
    pub(crate) sync: Option<String>,
    pub(crate) cap: u64,
}

/// An entry to restore.
pub(crate) struct Entry {
    pub(crate) id: i64,
    pub(crate) kind: String,
    pub(crate) path: String,
    /// A sync engine delete: restored through its guards.
    pub(crate) sync: bool,
    pub(crate) files: Vec<EntryFile>,
}

pub(crate) struct EntryFile {
    pub(crate) path: String,
    pub(crate) kind: String,
    pub(crate) hash: String,
    /// The note row holding its versions.
    pub(crate) note: Option<i64>,
}

/// A file to keep: a regular one inside the vault, never through a symlink, at most `cap` bytes
/// (`None` above).
fn read_capped(root: &Path, rel: &str, cap: u64) -> std::io::Result<Option<Vec<u8>>> {
    let path = root.join(rel);
    let other = |why: &str| std::io::Error::other(format!("{rel}: {why}"));
    let parent = path.parent().ok_or_else(|| other("no folder"))?;
    if !std::fs::canonicalize(parent)?.starts_with(root) {
        return Err(other("outside the vault"));
    }
    if !std::fs::symlink_metadata(&path)?.is_file() {
        return Err(other("not a regular file"));
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut options, libc::O_NOFOLLOW);
    let mut bytes = Vec::new();
    options
        .open(&path)?
        .take(cap.saturating_add(1))
        .read_to_end(&mut bytes)?;
    Ok((bytes.len() as u64 <= cap).then_some(bytes))
}

impl Store {
    /// One entry and its bytes in one transaction: all of it, or nothing.
    fn keep(&self, vault: &VaultCtx, capture: Capture) -> rusqlite::Result<Result<(), VaultError>> {
        // Sizes first: an over-cap delete writes nothing.
        let mut total = 0u64;
        for (path, _) in &capture.files {
            match std::fs::symlink_metadata(vault.root.join(path)) {
                Ok(meta) => total = total.saturating_add(meta.len()),
                Err(e) => return Ok(Err(e.into())),
            }
        }
        if total > capture.cap {
            return Ok(Err(too_large()));
        }
        let row = self.vault_row(vault)?;
        let via = match (&capture.sync, &capture.actor.via) {
            (Some(target), _) => format!("sync {target}"),
            (None, Some(via)) => via.to_string(),
            (None, None) => "web".into(),
        };
        let (user, name) = match capture.sync {
            Some(_) => (None, None),
            None => {
                let author = capture.actor.author;
                let name = self
                    .runtime
                    .block_on(vault.identities.identity_of(author))
                    .0;
                let user = match author {
                    Author::User(id) => Some(id),
                    _ => None,
                };
                (user, Some(name))
            }
        };
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO trash (vault, kind, path, at, by_user, by_name, via, files, size) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0)",
            params![row, capture.kind, capture.path, now(), user, name, via, capture.files.len() as i64],
        )?;
        let entry = tx.last_insert_rowid();
        let mut size = 0u64;
        for (path, kind) in &capture.files {
            // Dropping the transaction undoes the entry.
            let bytes = match read_capped(&vault.root, path, capture.cap - size) {
                Ok(Some(bytes)) => bytes,
                Ok(None) => return Ok(Err(too_large())),
                Err(e) => return Ok(Err(e.into())),
            };
            size += bytes.len() as u64;
            let hash = hash(&bytes);
            tx.execute(
                "INSERT OR IGNORE INTO blob (hash, size, data) VALUES (?1, ?2, ?3)",
                params![hash, bytes.len() as i64, bytes],
            )?;
            let note = match *kind {
                "note" => self.find_note(vault, path)?,
                _ => None,
            };
            tx.execute(
                "INSERT INTO trash_file (trash, path, hash, note, kind) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![entry, path, hash, note, kind],
            )?;
        }
        tx.execute(
            "UPDATE trash SET size = ?2 WHERE id = ?1",
            params![entry, size as i64],
        )?;
        tx.commit()?;
        Ok(Ok(()))
    }

    fn entry(&self, vault: &VaultCtx, id: i64) -> rusqlite::Result<Option<Entry>> {
        let row = self.vault_row(vault)?;
        let found = self
            .conn
            .query_row(
                "SELECT kind, path, via FROM trash WHERE id = ?1 AND vault = ?2",
                params![id, row],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                },
            )
            .optional()?;
        let Some((kind, path, via)) = found else {
            return Ok(None);
        };
        let files = self
            .conn
            .prepare(
                "SELECT path, kind, hash, note FROM trash_file WHERE trash = ?1 ORDER BY path",
            )?
            .query_map([id], |r| {
                Ok(EntryFile {
                    path: r.get(0)?,
                    kind: r.get(1)?,
                    hash: r.get(2)?,
                    note: r.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Some(Entry {
            id,
            kind,
            path,
            sync: via.starts_with("sync "),
            files,
        }))
    }

    /// Removes entry `id` of this vault and the blobs only it named; `false` when there is none.
    fn discard(&self, vault: &VaultCtx, id: i64) -> rusqlite::Result<bool> {
        let row = self.vault_row(vault)?;
        let tx = self.conn.unchecked_transaction()?;
        let hashes: Vec<String> = tx
            .prepare("SELECT DISTINCT hash FROM trash_file WHERE trash = (SELECT id FROM trash WHERE id = ?1 AND vault = ?2)")?
            .query_map(params![id, row], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        tx.execute(
            "DELETE FROM trash_file WHERE trash = (SELECT id FROM trash WHERE id = ?1 AND vault = ?2)",
            params![id, row],
        )?;
        let gone = tx.execute(
            "DELETE FROM trash WHERE id = ?1 AND vault = ?2",
            params![id, row],
        )?;
        collect_blobs(&tx, &hashes)?;
        tx.commit()?;
        Ok(gone > 0)
    }

    /// A restored entry: each note row (and its versions) follows its file, and the entry goes.
    fn reattach(&self, vault: &VaultCtx, id: i64, notes: &[(i64, String)]) -> rusqlite::Result<()> {
        for (note, path) in notes {
            // A row still live there is of a file that went away outside the app.
            let key = crate::vault::fold_path(vault.folds_case, path);
            let row = self.vault_row(vault)?;
            self.conn.execute(
                "DELETE FROM pending WHERE note IN (SELECT id FROM note WHERE vault = ?1 AND key = ?2 AND deleted = 0 AND id <> ?3)",
                params![row, key, note],
            )?;
            self.conn.execute(
                "UPDATE note SET deleted = 1 WHERE vault = ?1 AND key = ?2 AND deleted = 0 AND id <> ?3",
                params![row, key, note],
            )?;
            self.conn.execute(
                "UPDATE note SET path = ?2, key = ?3, deleted = 0 WHERE id = ?1",
                params![note, path, key],
            )?;
        }
        self.discard(vault, id)?;
        Ok(())
    }
}

impl Sink {
    /// Stores the entry before the caller removes anything (fail closed): an error means no
    /// entry, so nothing may be removed.
    pub(crate) async fn keep(&self, capture: Capture) -> Result<(), VaultError> {
        self.ask(move |store, ctx| store.keep(ctx, capture)).await?
    }

    pub(crate) async fn entry(&self, id: i64) -> Result<Entry, VaultError> {
        self.ask(move |store, ctx| store.entry(ctx, id))
            .await?
            .ok_or_else(missing)
    }

    pub(crate) async fn blob(&self, hash: String) -> Result<Vec<u8>, VaultError> {
        self.ask(move |store, _| {
            store
                .conn
                .query_row("SELECT data FROM blob WHERE hash = ?1", [hash], |r| {
                    r.get(0)
                })
        })
        .await
    }

    pub(crate) async fn reattach(
        &self,
        id: i64,
        notes: Vec<(i64, String)>,
    ) -> Result<(), VaultError> {
        self.ask(move |store, ctx| store.reattach(ctx, id, &notes))
            .await
    }
}

/// The columns `item` reads.
const ITEM: &str = "id, kind, path, at, by_name, via, files, size";

fn item(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    let via: String = r.get(5)?;
    let origin = match via.starts_with("sync ") {
        true => via.as_str(),
        false => "app",
    };
    Ok(json!({
        "id": r.get::<_, i64>(0)?,
        "kind": r.get::<_, String>(1)?,
        "path": r.get::<_, String>(2)?,
        "at": r.get::<_, i64>(3)?,
        "by": who(r.get(4)?),
        "origin": origin,
        "via": via,
        "files": r.get::<_, i64>(6)?,
        "size": r.get::<_, i64>(7)?,
    }))
}

/// `{ entries: [{ id, kind, path, at, by, origin, via, files, size }], next }`, newest first.
async fn list(vault: &Vault, before: Option<i64>, limit: usize) -> Result<Value, VaultError> {
    let limit = limit.clamp(1, PAGE);
    sink(vault)?
        .ask(move |store, ctx| {
            let row = store.vault_row(ctx)?;
            let mut entries: Vec<Value> = store
                .conn
                .prepare(&format!(
                    "SELECT {ITEM} FROM trash WHERE vault = ?1 AND (?2 IS NULL OR id < ?2) ORDER BY id DESC LIMIT ?3"
                ))?
                .query_map(params![row, before, limit as i64 + 1], item)?
                .collect::<rusqlite::Result<_>>()?;
            let next = (entries.len() > limit).then(|| {
                entries.truncate(limit);
                entries[limit - 1]["id"].clone()
            });
            Ok(json!({ "entries": entries, "next": next }))
        })
        .await
}

/// `[{ path, kind, size, note }]`: the files of one entry (`note`: a note's id).
async fn files(vault: &Vault, id: i64) -> Result<Value, VaultError> {
    let sink = sink(vault)?;
    sink.entry(id).await?;
    sink.ask(move |store, _| {
        let files: Vec<Value> = store
            .conn
            .prepare("SELECT f.path, f.kind, b.size FROM trash_file f JOIN blob b ON b.hash = f.hash WHERE f.trash = ?1 ORDER BY f.path")?
            .query_map([id], |r| {
                let path: String = r.get(0)?;
                let kind: String = r.get(1)?;
                let note = (kind == "note").then(|| path.strip_suffix(".md").unwrap_or(&path));
                Ok(json!({ "path": path, "kind": kind, "size": r.get::<_, i64>(2)?, "note": note }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Value::Array(files))
    })
    .await
}

async fn discard(vault: &Vault, id: i64) -> Result<(), VaultError> {
    let gone = sink(vault)?
        .ask(move |store, ctx| store.discard(ctx, id))
        .await?;
    match gone {
        true => Ok(()),
        false => Err(missing()),
    }
}

/// Removes every entry of this vault; how many went.
async fn empty(vault: &Vault) -> Result<usize, VaultError> {
    sink(vault)?
        .ask(move |store, ctx| {
            let row = store.vault_row(ctx)?;
            let ids: Vec<i64> = store
                .conn
                .prepare("SELECT id FROM trash WHERE vault = ?1")?
                .query_map([row], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for id in &ids {
                store.discard(ctx, *id)?;
            }
            Ok(ids.len())
        })
        .await
}

// ---- Routes --------------------------------------------------------------------------------

pub(crate) fn routes() -> Router<Shared> {
    Router::new()
        .route("/api/trash", get(list_route))
        .route("/api/trash/empty", post(empty_route))
        .route("/api/trash/{entry}", get(entry_route).delete(delete_route))
        .route("/api/trash/{entry}/files/{*path}", get(file_route))
        .route("/api/trash/{entry}/restore", post(restore_route))
}

fn entry_id(raw: &str) -> Result<i64, ApiError> {
    raw.parse().map_err(|_| missing().into())
}

async fn list_route(
    Ui(_, vault): Ui,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<Value>, ApiError> {
    let number = |key: &str| {
        params
            .get(key)
            .map(|raw| {
                raw.trim()
                    .parse::<i64>()
                    .map_err(|_| ApiError::bad_request(&format!("\"{key}\" must be a number")))
            })
            .transpose()
    };
    let (before, limit) = (number("before")?, number("limit")?);
    let limit = limit.map_or(PAGE, |l| usize::try_from(l).unwrap_or(1));
    Ok(Json(list(&vault, before, limit).await?))
}

async fn entry_route(
    Ui(_, vault): Ui,
    UrlPath(entry): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    Ok(Json(files(&vault, entry_id(&entry)?).await?))
}

/// A file of an entry: a note's text, an attachment as the vault serves one, anything else as a
/// download. Never run as a page.
async fn file_route(
    Ui(_, vault): Ui,
    UrlPath((entry, path)): UrlPath<(String, String)>,
) -> Result<Response, ApiError> {
    let sink = sink(&vault)?;
    let file = sink
        .entry(entry_id(&entry)?)
        .await?
        .files
        .into_iter()
        .find(|file| file.path == path)
        .ok_or_else(missing)?;
    let data = sink.blob(file.hash).await?;
    let mime = match file.kind.as_str() {
        "attachment" => Some(
            type_of_name(&file.path)
                .filter(|mime| sniff(&data) == Some(*mime))
                .ok_or_else(|| {
                    ApiError::new(
                        StatusCode::UNSUPPORTED_MEDIA_TYPE,
                        "The file's content does not match its extension",
                    )
                })?,
        ),
        "note" => Some("text/plain; charset=utf-8"),
        _ => None,
    };
    let mut response = data.into_response();
    let headers = response.headers_mut();
    for (name, value) in safe_headers(mime.unwrap_or_default()) {
        headers.insert(name, HeaderValue::from_static(value));
    }
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(mime.unwrap_or("application/octet-stream")),
    );
    let disposition = match mime {
        Some(_) => "inline",
        None => "attachment",
    };
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static(disposition),
    );
    Ok(response)
}

/// `{}` → `{ path, renamed }`. Run as its own task: a caller going away never cuts it between
/// the files and the entry.
async fn restore_route(
    State(state): State<Shared>,
    Extension(actor): Extension<Actor>,
    Ui(vault_id, vault): Ui,
    UrlPath(entry): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    json_body(body)?;
    let id = entry_id(&entry)?;
    tokio::spawn(async move { restore(&state, (&vault_id, &vault), id, &actor).await })
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?
}

async fn restore(
    state: &AppState,
    (vault_id, vault): (&str, &Vault),
    id: i64,
    actor: &Actor,
) -> Result<Json<Value>, ApiError> {
    let restored = vault.restore_trashed(id, actor).await?;
    if restored.folder {
        state.emit_folder(actor, vault_id, &restored.path);
    }
    for (path, kind) in &restored.files {
        match kind.as_str() {
            "marker" => {}
            "note" => {
                let note = path.strip_suffix(".md").unwrap_or(path);
                state.emit(actor, vault_id, "created", Some(note));
            }
            "attachment" => {
                if let Ok(snapshot) = crate::server::snapshotter(state, vault_id) {
                    let size = vault.open_attachment(path).await.map_or(0, |f| f.1.len());
                    snapshot.tree_uploaded(path, size).await;
                }
                state.emit(actor, vault_id, "attachment", Some(path));
            }
            // A page, or any file a sync delete took.
            _ => state.emit(actor, vault_id, "page", Some(path)),
        }
    }
    state.emit_trash(vault_id);
    Ok(Json(
        json!({ "path": restored.path, "renamed": restored.renamed }),
    ))
}

async fn delete_route(
    State(state): State<Shared>,
    Ui(vault_id, vault): Ui,
    UrlPath(entry): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    discard(&vault, entry_id(&entry)?).await?;
    state.emit_trash(&vault_id);
    Ok(Json(json!({})))
}

async fn empty_route(
    State(state): State<Shared>,
    Ui(vault_id, vault): Ui,
) -> Result<Json<Value>, ApiError> {
    let removed = empty(&vault).await?;
    state.emit_trash(&vault_id);
    Ok(Json(json!({ "removed": removed })))
}
