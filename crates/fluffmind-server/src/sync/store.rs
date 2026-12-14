//! Sync rows of `fluffmind.db` (ADR-031 § 2.3, § 3): `sync_state` (per file, both sides at the
//! last sync), `sync_run` (the last run of each target, and the location its state is valid
//! for), `sync_credential` (secret settings in plain, with the origin they were typed for; never
//! answered nor logged), `sync_key` (each vault's `age` identity, the same way, ADR-031 § 4).

use rusqlite::{params, OptionalExtension};
use serde_json::Value;
use zeroize::Zeroizing;

use super::Tag;
use crate::auth::Store;

/// A `sync_state` row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateRow {
    pub path: String,
    pub hash: String,
    pub size: u64,
    pub mtime: i64,
    pub tag: Tag,
}

/// A `sync_run` row.
#[derive(Clone, Debug, Default)]
pub struct RunRow {
    pub status: String,
    pub summary: Value,
    pub error: Option<String>,
    pub finished_at: Option<i64>,
    pub location: Option<String>,
    pub conflicts: Vec<Value>,
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

impl Store {
    pub(crate) fn sync_state(&self, vault: &str, target: &str) -> Result<Vec<StateRow>, String> {
        let conn = self.conn();
        let mut statement = conn
            .prepare(
                "SELECT path, local_hash, local_size, local_mtime, remote_tag FROM sync_state \
                 WHERE vault = ?1 AND target = ?2 ORDER BY path",
            )
            .map_err(|e| e.to_string())?;
        let rows = statement
            .query_map(params![vault, target], |row| {
                Ok(StateRow {
                    path: row.get(0)?,
                    hash: row.get(1)?,
                    size: row.get::<_, i64>(2)? as u64,
                    mtime: row.get(3)?,
                    tag: Tag(row.get(4)?),
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
    }

    pub(crate) fn put_sync_state(
        &self,
        vault: &str,
        target: &str,
        row: &StateRow,
    ) -> Result<(), String> {
        self.conn()
            .execute(
                "INSERT OR REPLACE INTO sync_state (vault, target, path, local_hash, local_size, \
                 local_mtime, remote_tag, synced_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    vault,
                    target,
                    row.path,
                    row.hash,
                    row.size as i64,
                    row.mtime,
                    row.tag.0,
                    now()
                ],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    pub(crate) fn drop_sync_state(
        &self,
        vault: &str,
        target: &str,
        path: &str,
    ) -> Result<(), String> {
        self.conn()
            .execute(
                "DELETE FROM sync_state WHERE vault = ?1 AND target = ?2 AND path = ?3",
                params![vault, target, path],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// A new location (ADR-031 § 2.3): the state is dropped and `location` recorded, so nothing
    /// missing there reads as deleted.
    pub(crate) fn reset_sync_state(
        &self,
        vault: &str,
        target: &str,
        location: &str,
    ) -> Result<(), String> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        tx.execute(
            "DELETE FROM sync_state WHERE vault = ?1 AND target = ?2",
            params![vault, target],
        )
        .map_err(|e| e.to_string())?;
        tx.execute(
            "INSERT INTO sync_run (vault, target, status, location) VALUES (?1, ?2, 'never', ?3) \
             ON CONFLICT (vault, target) DO UPDATE SET location = excluded.location",
            params![vault, target, location],
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())
    }

    pub(crate) fn sync_run(&self, vault: &str, target: &str) -> Result<Option<RunRow>, String> {
        self.conn()
            .query_row(
                "SELECT status, summary, error, finished_at, location, conflicts FROM sync_run \
                 WHERE vault = ?1 AND target = ?2",
                params![vault, target],
                |row| {
                    let json = |text: String| serde_json::from_str(&text).unwrap_or_default();
                    Ok(RunRow {
                        status: row.get(0)?,
                        summary: json(row.get(1)?),
                        error: row.get(2)?,
                        finished_at: row.get(3)?,
                        location: row.get(4)?,
                        conflicts: serde_json::from_str(&row.get::<_, String>(5)?)
                            .unwrap_or_default(),
                    })
                },
            )
            .optional()
            .map_err(|e| e.to_string())
    }

    /// Records how a run ended; `conflicts` are added to the target's list.
    pub(crate) fn finish_sync_run(
        &self,
        vault: &str,
        target: &str,
        status: &str,
        summary: &Value,
        error: Option<&str>,
        conflicts: &[Value],
    ) -> Result<(), String> {
        let mut list = self
            .sync_run(vault, target)?
            .map(|run| run.conflicts)
            .unwrap_or_default();
        list.extend(conflicts.iter().cloned());
        self.conn()
            .execute(
                "INSERT INTO sync_run (vault, target, status, summary, error, finished_at, conflicts) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7) ON CONFLICT (vault, target) DO UPDATE SET \
                 status = excluded.status, summary = excluded.summary, error = excluded.error, \
                 finished_at = excluded.finished_at, conflicts = excluded.conflicts",
                params![
                    vault,
                    target,
                    status,
                    summary.to_string(),
                    error,
                    now(),
                    Value::from(list).to_string()
                ],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// The conflict list, rewritten (copies the user removed leave it).
    pub(crate) fn set_sync_conflicts(
        &self,
        vault: &str,
        target: &str,
        conflicts: &[Value],
    ) -> Result<(), String> {
        self.conn()
            .execute(
                "UPDATE sync_run SET conflicts = ?3 WHERE vault = ?1 AND target = ?2",
                params![vault, target, Value::from(conflicts.to_vec()).to_string()],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// `(field, value, origin)` of every stored secret of the target.
    pub(crate) fn sync_secrets(
        &self,
        vault: &str,
        target: &str,
    ) -> Result<Vec<(String, String, String)>, String> {
        let conn = self.conn();
        let mut statement = conn
            .prepare(
                "SELECT field, value, origin FROM sync_credential WHERE vault = ?1 AND target = ?2",
            )
            .map_err(|e| e.to_string())?;
        let rows = statement
            .query_map(params![vault, target], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
    }

    pub(crate) fn set_sync_secret(
        &self,
        vault: &str,
        target: &str,
        (field, value, origin): (&str, &str, &str),
    ) -> Result<(), String> {
        self.conn()
            .execute(
                "INSERT OR REPLACE INTO sync_credential (vault, target, field, value, origin) \
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![vault, target, field, value, origin],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Removes one secret, or with `keep_origin` every secret typed for another origin.
    pub(crate) fn drop_sync_secrets(
        &self,
        vault: &str,
        target: &str,
        field: Option<&str>,
        keep_origin: Option<&str>,
    ) -> Result<(), String> {
        self.conn()
            .execute(
                "DELETE FROM sync_credential WHERE vault = ?1 AND target = ?2 \
                 AND (?3 IS NULL OR field = ?3) AND (?4 IS NULL OR origin <> ?4)",
                params![vault, target, field, keep_origin],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// The origin the target was last saved with, and whether an admin saved it.
    pub(crate) fn sync_origin(
        &self,
        vault: &str,
        target: &str,
    ) -> Result<Option<(String, bool)>, String> {
        self.conn()
            .query_row(
                "SELECT origin, admin FROM sync_origin WHERE vault = ?1 AND target = ?2",
                params![vault, target],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(|e| e.to_string())
    }

    pub(crate) fn set_sync_origin(
        &self,
        vault: &str,
        target: &str,
        origin: &str,
        admin: bool,
    ) -> Result<(), String> {
        self.conn()
            .execute(
                "INSERT OR REPLACE INTO sync_origin (vault, target, origin, admin) VALUES (?1, ?2, ?3, ?4)",
                params![vault, target, origin, admin],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// The vault's `age` identity (secret) for a run; never answered.
    pub(crate) fn sync_identity(&self, vault: &str) -> Result<Option<Zeroizing<String>>, String> {
        self.conn()
            .query_row(
                "SELECT identity FROM sync_key WHERE vault = ?1",
                params![vault],
                |row| row.get::<_, String>(0).map(Zeroizing::new),
            )
            .optional()
            .map_err(|e| e.to_string())
    }

    /// The vault's recipient (public key), when it has an identity.
    pub(crate) fn sync_recipient(&self, vault: &str) -> Result<Option<String>, String> {
        self.conn()
            .query_row(
                "SELECT recipient FROM sync_key WHERE vault = ?1",
                params![vault],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())
    }

    /// Keeps `identity` for the vault unless it has one: `false` then (never replaced).
    pub(crate) fn add_sync_identity(
        &self,
        vault: &str,
        identity: &str,
        recipient: &str,
    ) -> Result<bool, String> {
        self.conn()
            .execute(
                "INSERT OR IGNORE INTO sync_key (vault, identity, recipient, created_at) \
                 VALUES (?1, ?2, ?3, ?4)",
                params![vault, identity, recipient, now()],
            )
            .map(|n| n == 1)
            .map_err(|e| e.to_string())
    }

    pub(crate) fn drop_sync_identity(&self, vault: &str) -> Result<bool, String> {
        self.conn()
            .execute("DELETE FROM sync_key WHERE vault = ?1", params![vault])
            .map(|n| n == 1)
            .map_err(|e| e.to_string())
    }

    /// Encryption turned on or off (T1a): every synced file's remote copy in the old form (`raw`,
    /// `sealed_before` adding `.age`) is kept with its tag, to delete once re-uploaded; one still
    /// pending refuses (`false`): the last change is not applied yet. Rows carry the target's new
    /// `location`; the earlier rows (copies left there) stay until a run at the new location
    /// drops them (`keep_reform_at`: a left copy is a plain remote file again), so undoing the
    /// change before that run (`drop_reform`) finds them as they were.
    pub(crate) fn stage_reform(
        &self,
        vault: &str,
        target: &str,
        sealed_before: bool,
        location: &str,
    ) -> Result<bool, String> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        let pending: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM sync_reform WHERE vault = ?1 AND target = ?2 \
                 AND left_there = 0",
                params![vault, target],
                |row| row.get(0),
            )
            .map_err(|e| e.to_string())?;
        if pending > 0 {
            return Ok(false);
        }
        tx.execute(
            "INSERT OR REPLACE INTO sync_reform (vault, target, path, raw, tag, location) \
             SELECT vault, target, path, CASE WHEN ?3 THEN path || '.age' ELSE path END, \
             remote_tag, ?4 FROM sync_state WHERE vault = ?1 AND target = ?2",
            params![vault, target, sealed_before, location],
        )
        .map_err(|e| e.to_string())?;
        tx.commit().map_err(|e| e.to_string())?;
        Ok(true)
    }

    /// A change of encryption undone before any run applied it: what it staged for `location`
    /// goes (nothing deleted there); the copies left before it stay left.
    pub(crate) fn drop_reform(
        &self,
        vault: &str,
        target: &str,
        location: &str,
    ) -> Result<(), String> {
        self.conn()
            .execute(
                "DELETE FROM sync_reform WHERE vault = ?1 AND target = ?2 AND location = ?3",
                params![vault, target, location],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Each run: old-form copies staged for another location are not where it syncs (review
    /// of #336, round 5), whatever edited the target.
    pub(crate) fn keep_reform_at(
        &self,
        vault: &str,
        target: &str,
        location: &str,
    ) -> Result<(), String> {
        self.conn()
            .execute(
                "DELETE FROM sync_reform WHERE vault = ?1 AND target = ?2 AND location != ?3",
                params![vault, target, location],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// The target's old-form copies at `location`: `(path, raw, tag, left_there)`.
    pub(crate) fn reform(
        &self,
        vault: &str,
        target: &str,
        location: &str,
    ) -> Result<Vec<(String, String, Tag, bool)>, String> {
        let conn = self.conn();
        let mut statement = conn
            .prepare(
                "SELECT path, raw, tag, left_there FROM sync_reform \
                 WHERE vault = ?1 AND target = ?2 AND location = ?3 ORDER BY path",
            )
            .map_err(|e| e.to_string())?;
        let rows = statement
            .query_map(params![vault, target, location], |row| {
                Ok((row.get(0)?, row.get(1)?, Tag(row.get(2)?), row.get(3)?))
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
    }

    /// An old-form copy at `location` deleted (`left = false`), or left there because it
    /// changed (`true`).
    pub(crate) fn settle_reform(
        &self,
        vault: &str,
        target: &str,
        location: &str,
        path: &str,
        left: bool,
    ) -> Result<(), String> {
        let sql = match left {
            true => {
                "UPDATE sync_reform SET left_there = 1 \
                 WHERE vault = ?1 AND target = ?2 AND location = ?3 AND path = ?4"
            }
            false => {
                "DELETE FROM sync_reform \
                 WHERE vault = ?1 AND target = ?2 AND location = ?3 AND path = ?4"
            }
        };
        self.conn()
            .execute(sql, params![vault, target, location, path])
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// A removed target: its state, its last run, its credentials and its origin rule go (not
    /// the vault's identity, O1a).
    pub(crate) fn forget_sync_target(&self, vault: &str, target: &str) -> Result<(), String> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        for table in [
            "sync_state",
            "sync_run",
            "sync_credential",
            "sync_origin",
            "sync_reform",
        ] {
            tx.execute(
                &format!("DELETE FROM {table} WHERE vault = ?1 AND target = ?2"),
                params![vault, target],
            )
            .map_err(|e| e.to_string())?;
        }
        tx.commit().map_err(|e| e.to_string())
    }
}
