//! Per-user preferences (PLAN-043 R5c, PRD-044 decision 4): small settings each person keeps
//! per vault in `fluffmind.db`, never in `fluffmind.toml` or the notes. Only the pinned notes
//! for now. Solo modes (`none`, `pin`, `password`) have one implicit local user (a `NULL`
//! user, as a solo session); team mode keeps one set per account, and forward-auth signs in
//! as that same account.
//!
//! `GET|PUT /api/vaults/{vault}/prefs/pins` (`{ "pins": ["id", …] }`, in order): the caller's
//! own pins, on a vault they can read (the gate, `server::need`). Only ids of existing notes
//! are kept or returned; a note renamed or moved through the API keeps its pins
//! (`AppState::pins_moved`), a deleted one leaves them.

use std::collections::HashSet;

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{Path as UrlPath, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Extension, Json, Router};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};

use crate::auth::Store;
use crate::server::{json_body, ApiError, AppState, Shared};
use crate::team::{db, Member};
use crate::vault::Vault;

const PINS: &str = "pins";
/// Bounds what one account can store; far more than a sidebar shows.
const MAX_PINS: usize = 500;

impl Store {
    /// `user`'s pins on `vault`, in order (`None` = the solo owner).
    pub fn pins(&self, user: Option<i64>, vault: &str) -> Result<Vec<String>, ApiError> {
        let value: Option<String> = self
            .conn()
            .query_row(
                "SELECT value FROM pref WHERE user_id IS ?1 AND vault = ?2 AND key = ?3",
                params![user, vault, PINS],
                |row| row.get(0),
            )
            .optional()
            .map_err(db)?;
        Ok(value
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default())
    }

    /// Replaces `user`'s pins on `vault`; an empty list removes the row.
    pub fn set_pins(
        &self,
        user: Option<i64>,
        vault: &str,
        pins: &[String],
    ) -> Result<(), ApiError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(db)?;
        tx.execute(
            "DELETE FROM pref WHERE user_id IS ?1 AND vault = ?2 AND key = ?3",
            params![user, vault, PINS],
        )
        .map_err(db)?;
        if !pins.is_empty() {
            tx.execute(
                "INSERT INTO pref (user_id, vault, key, value) VALUES (?1, ?2, ?3, ?4)",
                params![user, vault, PINS, json!(pins).to_string()],
            )
            .map_err(db)?;
        }
        tx.commit().map_err(db)
    }

    /// A note (or a folder, with every note under it) moved to `to`, or was deleted (`None`):
    /// every user's pins on `vault` follow.
    pub(crate) fn move_pins(
        &self,
        vault: &str,
        from: &str,
        to: Option<&str>,
        folder: bool,
    ) -> Result<(), ApiError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(db)?;
        let rows: Vec<(i64, String)> = {
            let mut statement = tx
                .prepare("SELECT rowid, value FROM pref WHERE vault = ?1 AND key = ?2")
                .map_err(db)?;
            let rows = statement
                .query_map(params![vault, PINS], |row| Ok((row.get(0)?, row.get(1)?)))
                .map_err(db)?;
            rows.collect::<Result<_, _>>().map_err(db)?
        };
        for (row, value) in rows {
            let pins: Vec<String> = serde_json::from_str(&value).unwrap_or_default();
            let next = moved(&pins, from.trim(), to.map(str::trim), folder);
            if next == pins {
                continue;
            }
            match next.is_empty() {
                true => tx.execute("DELETE FROM pref WHERE rowid = ?1", [row]),
                false => tx.execute(
                    "UPDATE pref SET value = ?1 WHERE rowid = ?2",
                    params![json!(next).to_string(), row],
                ),
            }
            .map_err(db)?;
        }
        tx.commit().map_err(db)
    }
}

/// `pins` after `from` moved to `to` (`None`: deleted); with `folder`, the notes under it.
fn moved(pins: &[String], from: &str, to: Option<&str>, folder: bool) -> Vec<String> {
    let prefix = format!("{from}/");
    let map = |id: &str| -> Option<String> {
        if folder {
            match id.strip_prefix(&prefix) {
                Some(rest) => to.map(|to| format!("{to}/{rest}")),
                None => Some(id.to_string()),
            }
        } else if id == from {
            to.map(str::to_string)
        } else {
            Some(id.to_string())
        }
    };
    dedup(pins.iter().filter_map(|id| map(id)))
}

/// First occurrence wins.
fn dedup(ids: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    ids.filter(|id| seen.insert(id.clone())).collect()
}

pub(crate) fn routes() -> Router<Shared> {
    Router::new().route(
        "/api/vaults/{vault}/prefs/pins",
        get(read_pins).put(write_pins),
    )
}

/// Whose preferences: the account in team mode, else the solo owner (`None`). The core's
/// bearer token in team mode is nobody's: 403.
fn owner(state: &AppState, member: Option<&Member>) -> Result<Option<i64>, ApiError> {
    match (&state.team, member) {
        (Some(_), Some(member)) => Ok(Some(member.id)),
        (Some(_), None) => Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Preferences belong to an account: sign in",
        )),
        (None, _) => Ok(None),
    }
}

fn store(state: &AppState) -> Result<&Store, ApiError> {
    state.store().ok_or_else(|| {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "Preferences need a data dir (fluffmind.db)",
        )
    })
}

/// The ids of `pins` that name a note of `vault` now.
async fn existing(vault: &Vault, pins: Vec<String>) -> Result<Vec<String>, ApiError> {
    let (notes, _) = vault.list_notes().await?;
    let ids: HashSet<String> = notes.into_iter().map(|n| n.id).collect();
    Ok(pins.into_iter().filter(|id| ids.contains(id)).collect())
}

async fn read_pins(
    State(state): State<Shared>,
    UrlPath(vault_id): UrlPath<String>,
    member: Option<Extension<Member>>,
) -> Result<Json<Value>, ApiError> {
    let vault = crate::server::vault(&state, &vault_id)?;
    let owner = owner(&state, member.as_ref().map(|m| &m.0))?;
    let pins = store(&state)?.pins(owner, &vault_id)?;
    Ok(Json(json!({ "pins": existing(&vault, pins).await? })))
}

/// `{ pins: [id, …] }`: unknown ids are dropped, duplicates kept once; answers with what was
/// stored.
async fn write_pins(
    State(state): State<Shared>,
    UrlPath(vault_id): UrlPath<String>,
    member: Option<Extension<Member>>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let vault = crate::server::vault(&state, &vault_id)?;
    let owner = owner(&state, member.as_ref().map(|m| &m.0))?;
    let body = json_body(body)?;
    let bad = || ApiError::bad_request("Body must include \"pins\": an array of note ids");
    let list = body.get("pins").and_then(Value::as_array).ok_or_else(bad)?;
    if list.len() > MAX_PINS {
        return Err(ApiError::bad_request(&format!(
            "At most {MAX_PINS} pinned notes per vault"
        )));
    }
    let ids = list
        .iter()
        .map(|v| v.as_str().map(|s| s.trim().to_string()).ok_or_else(bad))
        .collect::<Result<Vec<_>, _>>()?;
    // Under the vault lock: a rename cannot land between the check and the store, so an old
    // id is never stored after the rename moved the pins (`AppState::pins_moved`).
    let lock = vault.write_lock();
    let _guard = lock.lock().await;
    let pins = existing(&vault, dedup(ids.into_iter())).await?;
    store(&state)?.set_pins(owner, &vault_id, &pins)?;
    Ok(Json(json!({ "pins": pins })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn pins_follow_a_moved_or_deleted_note_or_folder() {
        let pins = ids(&["a", "dir/b", "dir/sub/c", "dir", "dirx/d"]);
        assert_eq!(
            moved(&pins, "a", Some("z"), false),
            ids(&["z", "dir/b", "dir/sub/c", "dir", "dirx/d"])
        );
        assert_eq!(
            moved(&pins, "a", None, false),
            ids(&["dir/b", "dir/sub/c", "dir", "dirx/d"])
        );
        // A folder takes the notes under it, not a note of the same name or a sibling prefix.
        assert_eq!(
            moved(&pins, "dir", Some("new/place"), true),
            ids(&["a", "new/place/b", "new/place/sub/c", "dir", "dirx/d"])
        );
        assert_eq!(
            moved(&pins, "dir", None, true),
            ids(&["a", "dir", "dirx/d"])
        );
        // A move onto an id already pinned keeps one.
        assert_eq!(moved(&ids(&["a", "b"]), "a", Some("b"), false), ids(&["b"]));
    }

    #[test]
    fn the_solo_owner_and_each_account_keep_their_own_pins() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let ann = store.create_user("ann@x.org", "ann", None, false).unwrap();
        store.set_pins(None, "v", &ids(&["solo"])).unwrap();
        store.set_pins(Some(ann), "v", &ids(&["x", "y"])).unwrap();
        store.set_pins(Some(ann), "w", &ids(&["other"])).unwrap();
        assert_eq!(store.pins(None, "v").unwrap(), ids(&["solo"]));
        assert_eq!(store.pins(Some(ann), "v").unwrap(), ids(&["x", "y"]));
        store.set_pins(None, "v", &ids(&["solo2"])).unwrap();
        assert_eq!(store.pins(None, "v").unwrap(), ids(&["solo2"]), "replaced");

        store.move_pins("v", "x", Some("x2"), false).unwrap();
        assert_eq!(store.pins(Some(ann), "v").unwrap(), ids(&["x2", "y"]));
        assert_eq!(
            store.pins(Some(ann), "w").unwrap(),
            ids(&["other"]),
            "other vault"
        );
        store.move_pins("v", "solo2", None, false).unwrap();
        assert_eq!(store.pins(None, "v").unwrap(), Vec::<String>::new());
        store.set_pins(Some(ann), "v", &[]).unwrap();
        assert_eq!(store.pins(Some(ann), "v").unwrap(), Vec::<String>::new());
    }
}
