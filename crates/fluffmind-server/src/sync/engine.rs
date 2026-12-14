//! One run of a sync target (ADR-031 § 2): list both sides (a failed or partial remote listing
//! aborts before any action), plan (`plan.rs`), stop for the first-run dry run or the
//! mass-delete guard unless confirmed, then apply. Network calls never hold the vault lock;
//! each local write takes it (waiting for a move job, ADR-028), goes through the vault's sync
//! write path and records the new `sync_state` row before releasing it, so the watcher and the
//! next run see no edit. Engine writes never schedule a run (`AppState::emit_from_sync`).

use std::time::Duration;

use serde_json::{json, Value};
use tokio::time::Instant;

use super::plan::{self, Action};
use super::schedule::Ended;
use super::store::StateRow;
use super::{
    fingerprint, hash, redact, settings_for, BackendError, BackendSpec, RemoteEntry, Settings,
    SyncBackend, Tag,
};
use crate::attachments::is_attachment;
use crate::auth::Store;
use crate::config::{SyncTarget, VaultEntry};
use crate::modules::FieldType;
use crate::server::{self, ApiError, AppState, Shared};
use crate::vault::{sync_excluded, SyncFile, Vault};

/// Pulled files larger than this are skipped and listed, never truncated (PRD-050).
pub const PULL_CAP: u64 = 25 * 1024 * 1024;
/// A run deleting more files than this, or more than half the synced files, waits for a
/// confirm (Q2a).
pub const MASS_DELETE_FILES: usize = 500;

/// A configured target whose module is on for its vault (else 404: off means absent).
pub(crate) fn find(
    state: &AppState,
    vault: &str,
    id: &str,
) -> Result<(VaultEntry, SyncTarget, &'static BackendSpec), ApiError> {
    let missing = || ApiError::not_found("Unknown sync target");
    let entry = state
        .vault_entries()
        .into_iter()
        .find(|e| e.id == vault)
        .ok_or_else(missing)?;
    let target = entry
        .sync
        .iter()
        .find(|t| t.id == id)
        .cloned()
        .ok_or_else(missing)?;
    let spec = state
        .sync_backend(&target.kind)
        .filter(|_| state.module_on(&target.kind, Some(vault)))
        .ok_or_else(missing)?;
    Ok((entry, target, spec))
}

pub(crate) fn interval(target: &SyncTarget) -> Duration {
    Duration::from_secs(target.interval_minutes * 60)
}

/// How a run ended: `status` is `ok`, `error`, `signed-out`, `forbidden`, `dry-run` (a first
/// run into a non-empty vault waits for a confirm) or `paused` (the mass-delete guard).
pub(crate) struct Outcome {
    pub(crate) status: &'static str,
    pub(crate) summary: Value,
    pub(crate) error: Option<String>,
    conflicts: Vec<Value>,
}

impl Outcome {
    fn ended(&self) -> Ended {
        match self.status {
            "error" => Ended::Failed,
            "signed-out" | "forbidden" => Ended::Stopped,
            _ => Ended::Ok,
        }
    }

    fn stopped(status: &'static str, error: String) -> Self {
        Self {
            status,
            summary: json!({}),
            error: Some(error),
            conflicts: Vec::new(),
        }
    }
}

/// A run of the scheduler; `false` when it could not run (target gone, module off).
pub(crate) async fn scheduled(state: &Shared, vault: &str, target: &str) -> bool {
    run(state, vault, target, false).await.is_ok()
}

/// Runs the target now (one run at a time per target), records how it ended in `sync_run`,
/// moves its schedule and sends an SSE `sync` event. `confirmed`: past the dry run and the
/// mass-delete guard.
pub(crate) async fn run(
    state: &Shared,
    vault_id: &str,
    target_id: &str,
    confirmed: bool,
) -> Result<Outcome, ApiError> {
    let (_, target, _) = find(state, vault_id, target_id)?;
    let slot = state.syncs.slot(vault_id, target_id, interval(&target));
    let _running = slot.running.lock().await;
    let outcome = run_once(state, vault_id, target_id, confirmed).await?;
    if let Some(store) = state.store() {
        store
            .finish_sync_run(
                vault_id,
                target_id,
                outcome.status,
                &outcome.summary,
                outcome.error.as_deref(),
                &outcome.conflicts,
            )
            .map_err(crate::team::server_error)?;
    }
    if let Some(error) = &outcome.error {
        eprintln!(
            "fluffmind: sync {vault_id}/{target_id}: {}: {error}",
            outcome.status
        );
    }
    slot.timing().finished(Instant::now(), outcome.ended());
    state.emit_from_sync(vault_id, "sync", Some(target_id));
    Ok(outcome)
}

async fn run_once(
    state: &Shared,
    vault_id: &str,
    target_id: &str,
    confirmed: bool,
) -> Result<Outcome, ApiError> {
    let (_, target, spec) = find(state, vault_id, target_id)?;
    let store = state
        .store()
        .ok_or_else(|| ApiError::not_found("Sync needs a data dir"))?;
    let vault = server::vault(state, vault_id)?;
    let db = |e: String| crate::team::server_error(e);
    // A new location (ADR-031 § 2.3): nothing missing there reads as deleted.
    let location = fingerprint(spec.module, &target);
    let last = store.sync_run(vault_id, target_id).map_err(db)?;
    if last.and_then(|run| run.location).as_deref() != Some(location.as_str()) {
        store
            .reset_sync_state(vault_id, target_id, &location)
            .map_err(db)?;
    }
    let settings = settings_for(
        spec.module,
        &target,
        store.sync_secrets(vault_id, target_id).map_err(db)?,
    );
    let missing: Vec<&str> = spec
        .module
        .schema
        .iter()
        .filter(|f| f.kind == FieldType::Secret && f.required)
        .filter(|f| settings.secret(f.name).is_none())
        .map(|f| f.name)
        .collect();
    if !missing.is_empty() {
        return Ok(Outcome::stopped(
            "signed-out",
            format!("Credentials needed: {}", missing.join(", ")),
        ));
    }
    let backend = match (spec.build)(&settings) {
        Ok(backend) => backend,
        Err(e) => return Ok(Outcome::stopped("error", redact(&e, &settings))),
    };
    let run = Run {
        state,
        vault_id,
        target: &target,
        vault: &vault,
        store,
        backend,
        settings,
        counts: Counts::default(),
        skipped: Vec::new(),
        errors: Vec::new(),
        conflicts: Vec::new(),
    };
    Ok(run.go(confirmed).await)
}

#[derive(Default)]
struct Counts {
    pushed: usize,
    pulled: usize,
    deleted_remote: usize,
    deleted_local: usize,
    renamed: usize,
    recorded: usize,
}

/// A 401 or 403 from the backend: the run ends there.
enum Stop {
    SignedOut(String),
    Forbidden(String),
}

struct Run<'a> {
    state: &'a Shared,
    vault_id: &'a str,
    target: &'a SyncTarget,
    vault: &'a Vault,
    store: &'a Store,
    backend: Box<dyn SyncBackend>,
    settings: Settings,
    counts: Counts,
    skipped: Vec<Value>,
    errors: Vec<Value>,
    conflicts: Vec<Value>,
}

/// A remote path the engine may act on: relative, `/`-separated, no empty, `.` or `..` segment.
fn safe_path(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && !path.contains('\0')
        && path
            .split('/')
            .all(|s| !s.is_empty() && s != "." && s != "..")
}

/// `notes/idea.md` → `notes/idea.conflict-<target>-<YYYYMMDD-HHMMSS>.md` (B2a), `-<n>` added
/// while taken.
fn conflict_name(path: &str, target: &str, secs: i64, n: usize) -> String {
    let iso = crate::agent::iso(secs);
    let stamp = format!(
        "{}-{}",
        iso[..10].replace('-', ""),
        iso[11..19].replace(':', "")
    );
    let (dir, name) = match path.rsplit_once('/') {
        Some((dir, name)) => (format!("{dir}/"), name),
        None => (String::new(), path),
    };
    let suffix = match n {
        0 => format!("conflict-{target}-{stamp}"),
        n => format!("conflict-{target}-{stamp}-{n}"),
    };
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{dir}{stem}.{suffix}.{ext}"),
        _ => format!("{dir}{name}.{suffix}"),
    }
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

impl Run<'_> {
    fn redacted(&self, text: impl std::fmt::Display) -> String {
        redact(&text.to_string(), &self.settings)
    }

    fn fail(&mut self, path: &str, error: impl std::fmt::Display) {
        let error = self.redacted(error);
        self.errors.push(json!({ "path": path, "error": error }));
    }

    fn skip(&mut self, path: &str, reason: &str) {
        self.skipped.push(json!({ "path": path, "reason": reason }));
    }

    /// A 401 / 403 stops the run; anything else is listed against `path`.
    fn backend_error(&mut self, path: &str, error: BackendError) -> Result<(), Stop> {
        match error {
            BackendError::SignedOut(m) => Err(Stop::SignedOut(self.redacted(m))),
            BackendError::Forbidden(m) => Err(Stop::Forbidden(self.redacted(m))),
            other => {
                self.fail(path, other);
                Ok(())
            }
        }
    }

    fn record(&mut self, file: &SyncFile, hash: String, tag: Tag) {
        let row = StateRow {
            path: file.path.clone(),
            hash,
            size: file.size,
            mtime: file.mtime,
            tag,
        };
        if let Err(e) = self
            .store
            .put_sync_state(self.vault_id, &self.target.id, &row)
        {
            self.fail(&file.path, e);
        }
    }

    fn forget(&mut self, path: &str) {
        if let Err(e) = self
            .store
            .drop_sync_state(self.vault_id, &self.target.id, path)
        {
            self.fail(path, e);
        }
    }

    /// The SSE event of a local change the engine made; never schedules a run.
    fn emit(&self, path: &str, change: &'static str) {
        match path.strip_suffix(".md") {
            Some(id) => self.state.emit_from_sync(self.vault_id, change, Some(id)),
            None if is_attachment(path) => {
                self.state
                    .emit_from_sync(self.vault_id, "attachment", Some(path))
            }
            None => self.state.emit_from_sync(self.vault_id, "tree", None),
        }
    }

    /// The local file `path` as `(bytes, file)` if it still hashes to `expect`.
    async fn local_if(&mut self, path: &str, expect: &str) -> Option<(Vec<u8>, SyncFile)> {
        match self.vault.sync_read(path).await {
            Ok(Some((bytes, file))) if hash(&bytes) == expect => Some((bytes, file)),
            Ok(_) => None,
            Err(e) => {
                self.fail(path, e.message());
                None
            }
        }
    }

    async fn go(mut self, confirmed: bool) -> Outcome {
        let remote = match self.backend.list().await {
            Ok(remote) => remote,
            // A missing listing is never read as remote deletes: nothing is done.
            Err(BackendError::SignedOut(m)) => {
                return Outcome::stopped("signed-out", self.redacted(m))
            }
            Err(BackendError::Forbidden(m)) => {
                return Outcome::stopped("forbidden", self.redacted(m))
            }
            Err(e) => {
                let error = format!("The remote listing failed: {}", self.redacted(e));
                return Outcome::stopped("error", error);
            }
        };
        let remote = self.usable(remote);
        let files = match self.vault.sync_files().await {
            Ok(files) => files,
            Err(e) => {
                let error = format!("The vault listing failed: {}", e.message());
                return Outcome::stopped("error", error);
            }
        };
        let rows = match self.store.sync_state(self.vault_id, &self.target.id) {
            Ok(rows) => rows,
            Err(e) => return Outcome::stopped("error", e),
        };
        let local = self.hashed(files, &rows).await;
        let synced: Vec<plan::Synced> = rows
            .iter()
            .map(|r| plan::Synced {
                path: r.path.clone(),
                hash: r.hash.clone(),
                tag: r.tag.clone(),
            })
            .collect();
        let actions = plan::plan(
            self.target.mode,
            &local,
            &remote,
            &synced,
            |p| self.vault.sync_key(p),
            self.backend.caps().rename,
        );
        if !confirmed {
            let deletes = actions.iter().filter(|a| a.deletes()).count();
            let first = rows.is_empty() && !remote.is_empty() && !local.is_empty();
            let guard = deletes > MASS_DELETE_FILES || deletes * 2 > rows.len();
            if (first && !actions.is_empty()) || (deletes > 0 && guard) {
                let status = if first { "dry-run" } else { "paused" };
                return Outcome {
                    status,
                    summary: json!({ "plan": preview(&actions), "synced": rows.len() }),
                    error: None,
                    conflicts: Vec::new(),
                };
            }
        }
        let stop = self.apply(actions).await.err();
        let summary = json!({
            "pushed": self.counts.pushed,
            "pulled": self.counts.pulled,
            "deletedRemote": self.counts.deleted_remote,
            "deletedLocal": self.counts.deleted_local,
            "renamed": self.counts.renamed,
            "recorded": self.counts.recorded,
            "conflicts": self.conflicts.len(),
            "skipped": self.skipped,
            "errors": self.errors,
        });
        let (status, error) = match stop {
            Some(Stop::SignedOut(m)) => ("signed-out", Some(m)),
            Some(Stop::Forbidden(m)) => ("forbidden", Some(m)),
            None if self.errors.is_empty() => ("ok", None),
            None => (
                "error",
                Some(format!("{} file(s) failed", self.errors.len())),
            ),
        };
        Outcome {
            status,
            summary,
            error,
            conflicts: self.conflicts,
        }
    }

    /// The remote entries the engine may act on: exclusions skipped (as locally), unsafe paths
    /// and names that collide here listed and left alone.
    fn usable(&mut self, remote: Vec<RemoteEntry>) -> Vec<plan::Remote> {
        let mut keys: std::collections::HashMap<String, usize> = Default::default();
        for entry in &remote {
            *keys.entry(self.vault.sync_key(&entry.path)).or_default() += 1;
        }
        let mut usable = Vec::new();
        for entry in remote {
            if !safe_path(&entry.path) {
                self.fail(&entry.path, "refused: not a safe path");
            } else if sync_excluded(&entry.path) {
            } else if keys[&self.vault.sync_key(&entry.path)] > 1 {
                self.fail(
                    &entry.path,
                    "refused: another remote file has the same name here",
                );
            } else {
                usable.push(plan::Remote {
                    path: entry.path,
                    tag: entry.tag,
                    size: entry.size,
                });
            }
        }
        usable
    }

    /// Each local file with its hash: from `sync_state` when its size and time did not change.
    async fn hashed(&mut self, files: Vec<SyncFile>, rows: &[StateRow]) -> Vec<plan::Local> {
        let mut local = Vec::with_capacity(files.len());
        for file in files {
            let known = rows
                .iter()
                .find(|r| r.path == file.path && r.size == file.size && r.mtime == file.mtime);
            let hash = match known {
                Some(row) => row.hash.clone(),
                None => match self.vault.sync_read(&file.path).await {
                    Ok(Some((bytes, _))) => hash(&bytes),
                    // Gone since the walk.
                    Ok(None) => continue,
                    Err(e) => {
                        self.fail(&file.path, e.message());
                        continue;
                    }
                },
            };
            local.push(plan::Local {
                path: file.path,
                hash,
                size: file.size,
            });
        }
        local
    }

    async fn apply(&mut self, actions: Vec<Action>) -> Result<(), Stop> {
        let rank = |a: &Action| match a {
            Action::Rename { .. } => 0,
            Action::Push { .. } | Action::Pull { .. } | Action::Conflict { .. } => 1,
            _ => 2,
        };
        let mut actions = actions;
        actions.sort_by_key(rank);
        for action in actions {
            if !self.state.module_on(&self.target.kind, Some(self.vault_id)) {
                // Turned off meanwhile: the run ends cleanly.
                break;
            }
            match action {
                Action::Push {
                    local,
                    remote,
                    hash,
                    if_match,
                } => self.push(&local, &remote, &hash, if_match).await?,
                Action::Pull {
                    local,
                    remote,
                    tag,
                    size,
                    expect,
                } => self.pull(&local, &remote, tag, size, expect).await?,
                Action::Conflict {
                    local,
                    remote,
                    hash,
                    tag,
                    size,
                } => self.conflict(&local, &remote, &hash, tag, size).await?,
                Action::DeleteRemote {
                    remote,
                    if_match,
                    state,
                } => self.delete_remote(&remote, if_match, &state).await?,
                Action::DeleteLocal {
                    local,
                    expect,
                    state,
                } => self.delete_local(&local, &expect, &state).await,
                Action::Forget { state } => self.forget(&state),
                Action::Rename {
                    from,
                    from_tag,
                    state,
                    to,
                    hash,
                } => self.rename(&from, from_tag, &state, &to, &hash).await?,
            }
        }
        Ok(())
    }

    async fn push(
        &mut self,
        local: &str,
        remote: &str,
        expect: &str,
        if_match: Option<Tag>,
    ) -> Result<(), Stop> {
        // Changed or gone since the listing: the next run sees it.
        let Some((bytes, file)) = self.local_if(local, expect).await else {
            return Ok(());
        };
        match self.backend.put(remote, bytes, if_match.as_ref()).await {
            Ok(tag) => {
                self.record(&file, expect.to_string(), tag);
                self.counts.pushed += 1;
                Ok(())
            }
            Err(e) => self.backend_error(local, e),
        }
    }

    /// The remote bytes of `remote`, or `None` (too large: listed; gone or failed).
    async fn download(&mut self, remote: &str, size: u64) -> Result<Option<Vec<u8>>, Stop> {
        if size > PULL_CAP {
            self.skip(remote, "too-large");
            return Ok(None);
        }
        match self.backend.get(remote).await {
            Ok(bytes) if bytes.len() as u64 > PULL_CAP => {
                self.skip(remote, "too-large");
                Ok(None)
            }
            Ok(bytes) => Ok(Some(bytes)),
            Err(BackendError::NotFound) => Ok(None),
            Err(e) => self.backend_error(remote, e).map(|()| None),
        }
    }

    async fn pull(
        &mut self,
        local: &str,
        remote: &str,
        tag: Tag,
        size: u64,
        expect: Option<String>,
    ) -> Result<(), Stop> {
        let Some(bytes) = self.download(remote, size).await? else {
            return Ok(());
        };
        let held = self.vault.write_lock().lock_owned().await;
        let now = match self.vault.sync_read(local).await {
            Ok(now) => now.map(|(b, _)| hash(&b)),
            Err(e) => {
                self.fail(local, e.message());
                return Ok(());
            }
        };
        if now != expect {
            return Ok(());
        }
        // A GitHub vault keeps its tree limits (ADR-026 § 7).
        let snapshot = server::snapshotter(self.state, self.vault_id).ok();
        if let Some(snapshot) = &snapshot {
            if !snapshot
                .tree_room(bytes.len() as u64)
                .await
                .unwrap_or(false)
            {
                self.skip(local, "tree-limit");
                return Ok(());
            }
        }
        match self.vault.sync_write(&held, local, &bytes).await {
            Ok(file) => {
                self.record(&file, hash(&bytes), tag);
                if let Some(snapshot) = &snapshot {
                    snapshot.tree_uploaded(local, bytes.len() as u64).await;
                }
                drop(held);
                self.emit(
                    local,
                    if expect.is_some() {
                        "changed"
                    } else {
                        "created"
                    },
                );
                self.counts.pulled += 1;
            }
            Err(e) => self.fail(local, e.message()),
        }
        Ok(())
    }

    async fn conflict(
        &mut self,
        local: &str,
        remote: &str,
        expect: &str,
        tag: Tag,
        size: u64,
    ) -> Result<(), Stop> {
        let Some(theirs) = self.download(remote, size).await? else {
            return Ok(());
        };
        let Some((ours, file)) = self.local_if(local, expect).await else {
            return Ok(());
        };
        // The same bytes on both sides: nothing to keep apart.
        if hash(&theirs) == expect {
            self.record(&file, expect.to_string(), tag);
            self.counts.recorded += 1;
            return Ok(());
        }
        let held = self.vault.write_lock().lock_owned().await;
        if self.local_if(local, expect).await.is_none() {
            return Ok(());
        }
        let now = unix_now();
        let mut copy = conflict_name(local, &self.target.id, now, 0);
        for n in 2..100 {
            if !self.vault.sync_exists(&copy).await {
                break;
            }
            copy = conflict_name(local, &self.target.id, now, n);
        }
        let copy_file = match self.vault.sync_write(&held, &copy, &theirs).await {
            Ok(file) => file,
            Err(e) => {
                self.fail(local, e.message());
                return Ok(());
            }
        };
        drop(held);
        self.emit(&copy, "created");
        self.conflicts.push(json!({
            "path": local,
            "copy": copy,
            "at": crate::agent::iso(now),
        }));
        // Ours over the version we saw there, then theirs under the copy's name.
        let theirs_hash = hash(&theirs);
        match self.backend.put(remote, ours, Some(&tag)).await {
            Ok(tag) => {
                self.record(&file, expect.to_string(), tag);
                self.counts.pushed += 1;
            }
            Err(e) => self.backend_error(local, e)?,
        }
        match self.backend.put(&copy, theirs, None).await {
            Ok(tag) => {
                self.record(&copy_file, theirs_hash, tag);
                self.counts.pushed += 1;
            }
            Err(e) => self.backend_error(&copy, e)?,
        }
        Ok(())
    }

    async fn delete_remote(
        &mut self,
        remote: &str,
        if_match: Option<Tag>,
        state: &str,
    ) -> Result<(), Stop> {
        match self.backend.delete(remote, if_match.as_ref()).await {
            Ok(()) | Err(BackendError::NotFound) => {
                self.forget(state);
                self.counts.deleted_remote += 1;
                Ok(())
            }
            Err(e) => self.backend_error(remote, e),
        }
    }

    async fn delete_local(&mut self, local: &str, expect: &str, state: &str) {
        let held = self.vault.write_lock().lock_owned().await;
        // Edited since the listing: the next run pushes it (an edit wins).
        if self.local_if(local, expect).await.is_none() {
            return;
        }
        match self.vault.sync_delete(&held, local).await {
            Ok(_) => {
                self.forget(state);
                drop(held);
                self.emit(local, "deleted");
                self.counts.deleted_local += 1;
            }
            Err(e) => self.fail(local, e.message()),
        }
    }

    async fn rename(
        &mut self,
        from: &str,
        from_tag: Tag,
        state: &str,
        to: &str,
        expect: &str,
    ) -> Result<(), Stop> {
        let Some((_, file)) = self.local_if(to, expect).await else {
            return Ok(());
        };
        match self.backend.rename(from, to).await {
            Ok(tag) => {
                self.forget(state);
                self.record(&file, expect.to_string(), tag);
                self.counts.renamed += 1;
                Ok(())
            }
            Err(BackendError::SignedOut(m)) => Err(Stop::SignedOut(self.redacted(m))),
            Err(BackendError::Forbidden(m)) => Err(Stop::Forbidden(self.redacted(m))),
            // The destination appeared there meanwhile: never overwritten; the next run plans
            // it per the table (a conflict).
            Err(BackendError::Exists) => Ok(()),
            // Unsupported or failed: a create and a delete, each with its own checks.
            Err(_) => {
                self.push(to, to, expect, None).await?;
                self.delete_remote(from, Some(from_tag), state).await
            }
        }
    }
}

/// A plan's counts, for a dry run or a paused target.
fn preview(actions: &[Action]) -> Value {
    let count = |f: fn(&Action) -> bool| actions.iter().filter(|a| f(a)).count();
    json!({
        "upload": count(|a| matches!(a, Action::Push { .. })),
        "download": count(|a| matches!(a, Action::Pull { .. })),
        "conflicts": count(|a| matches!(a, Action::Conflict { .. })),
        "deleteRemote": count(|a| matches!(a, Action::DeleteRemote { .. })),
        "deleteLocal": count(|a| matches!(a, Action::DeleteLocal { .. })),
        "renames": count(|a| matches!(a, Action::Rename { .. })),
    })
}

/// `{ status, summary, error?, finishedAt? }` of the target's last run (`never` before one).
pub(crate) fn status_json(store: &Store, vault: &str, target: &str) -> Value {
    match store.sync_run(vault, target).ok().flatten() {
        Some(run) => {
            let mut body = json!({ "status": run.status, "summary": run.summary });
            if let Some(error) = run.error {
                body["error"] = json!(error);
            }
            if let Some(at) = run.finished_at {
                body["finishedAt"] = json!(crate::agent::iso(at));
            }
            body
        }
        None => json!({ "status": "never", "summary": {} }),
    }
}

#[cfg(test)]
mod tests;
