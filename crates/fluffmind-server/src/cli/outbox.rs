//! The outbox (ADR-034 § 7, PRD-052 § 4 D2 R1 R2, card A7): an agent's change is never lost when
//! its instance does not answer.
//!
//! - A change (`write`, `create`, `patch`, `move`, `restore`) the target did not take through an
//!   outage (no answer, a 502–504: `Server::request`) is sent again after 1 s, 2 s and 4 s, then
//!   kept as one JSON file (0600) in `<state dir>/fluffmind/outbox/` (0700) and the command exits 4. A
//!   permission state (A6) is never an outage. No token is kept: an entry names its credential
//!   by origin + vault.
//! - Every `note` command first sends the waiting entries again, oldest first; an origin that
//!   still does not answer is skipped for the rest of that run. A new change to a note with an
//!   entry waiting exits 4 `pending` (vault + note id in NFC, case-folded).
//! - Fallbacks, on the user's command only (`outbox apply`): `--git` commits the text on a local
//!   branch `fluffmind-outbox/<entry>` of the mapped checkout with git plumbing (the user's
//!   branch, index and working tree untouched, nothing pushed); `--local` writes the vault folder
//!   of this computer through the server's `Vault` guards, under A1's folder lock. Only changes
//!   carrying the agent's text have them: a template create or a move waits for Fluffmind, and a
//!   restore (a version id and a base hash, no text) `needs-server`; one the server answers 409
//!   on replay is reported and dropped (the version stays in its history).
//! - Reconciliation: an applied entry is replayed through Fluffmind with its base hash (the text
//!   already there: done; else the write; a 409: the text saved as
//!   `<id>.conflict-agent-<YYYYMMDD-HHMMSS>`), then its branch is deleted while it still points at
//!   the fallback commit.

use std::fs::{File, OpenOptions, TryLockError};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use clap::{ArgGroup, Args, Subcommand};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::{
    agent_path, check_id, client, credentials_file, finish, load_credentials, note_path,
    process_env_target, warn, Credentials, Exit, Mapping, Outcome, Server, BUSINESS, CONFIG,
    QUEUED,
};
use crate::snapshot::Actor;
use crate::vault::{content_hash, fold_path, patch_text, MoveOptions, Save, Vault, VaultError};

/// The note cap (`MAX_NOTE_BYTES`), for one entry's file.
const MAX_ENTRY: u64 = 16 * 1024 * 1024;
const MAX_ENTRIES: usize = 500;
const MAX_TOTAL: u64 = 256 * 1024 * 1024;
/// The waits between the attempts of one command.
const RETRY_SECS: [u64; 3] = [1, 2, 4];
/// All the attempts of one command, waits included: an agent never waits minutes on a server
/// that hangs.
const RETRY_BUDGET: Duration = Duration::from_secs(15);
/// One attempt (`/health` and the request).
// shortcut: a 16 MiB note over a slow link may need longer; raise it if uploads time out.
const ATTEMPT: Duration = Duration::from_secs(5);
/// One entry of a flush (its reads, the change, a conflict copy).
const FLUSH_ENTRY: Duration = Duration::from_secs(10);
/// A flush before a `note` command skips another origin that failed this recently.
const QUIET_SECS: i64 = 60;
/// `outbox list` flags an entry older than this.
const OLD_SECS: i64 = 30 * 24 * 3600;
const BRANCH_PREFIX: &str = "fluffmind-outbox/";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    Write,
    Create,
    Patch,
    Move,
    Restore,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Status {
    /// Waits for the instance; sent again before every `note` command.
    Queued,
    /// The instance refused it (other than a 409 with text to keep): `retry` or `drop` only.
    Failed,
    AppliedGit,
    AppliedLocal,
    /// Replayed into a conflict copy (`conflict`): the user merges, then drops it.
    Conflict,
    /// Done, but its fallback branch was moved or pushed (`notice`); otherwise removed.
    Settled,
}

/// A change to one note, as sent to `/api/agent/*`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub op: Op,
    pub note: String,
    /// The note's text (`write`, `create`), or the text a fallback wrote for a `patch`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<Map<String, Value>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unset: Vec<String>,
    /// `move`'s target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// The `contentHash` the change was made over (`write`, `patch`, `restore`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// `restore`'s version id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<i64>,
}

impl Change {
    pub fn new(op: Op, note: &str) -> Self {
        Self {
            op,
            note: note.to_string(),
            text: None,
            template: None,
            set: None,
            unset: Vec::new(),
            to: None,
            base: None,
            version: None,
        }
    }

    pub fn base(mut self, hash: &str) -> Self {
        self.base = Some(hash.to_string());
        self
    }

    fn request(&self) -> (Method, String, Value) {
        match self.op {
            Op::Write => (
                Method::PUT,
                note_path(&self.note, None),
                json!({ "content": self.text, "expectedContentHash": self.base }),
            ),
            Op::Create => {
                let mut body = json!({ "id": self.note });
                if let Some(template) = &self.template {
                    body["template"] = json!(template);
                }
                if let Some(text) = &self.text {
                    body["content"] = json!(text);
                }
                (Method::POST, agent_path(&["notes"], &[]), body)
            }
            Op::Patch => (
                Method::PATCH,
                note_path(&self.note, Some("frontmatter")),
                json!({
                    "set": self.set.clone().unwrap_or_default(),
                    "unset": self.unset,
                    "expectedContentHash": self.base,
                }),
            ),
            Op::Move => (
                Method::POST,
                note_path(&self.note, Some("move")),
                json!({ "to": self.to }),
            ),
            Op::Restore => (
                Method::POST,
                agent_path(
                    &[
                        "versions",
                        &self.version.unwrap_or_default().to_string(),
                        "restore",
                    ],
                    &[],
                ),
                json!({ "id": self.note, "expectedContentHash": self.base }),
            ),
        }
    }

    /// Carries the agent's text, so a fallback can write it (a template create, a move or a
    /// restore does not: they wait for Fluffmind).
    fn has_text(&self) -> bool {
        match self.op {
            Op::Write | Op::Patch => true,
            Op::Create => self.template.is_none(),
            Op::Move | Op::Restore => false,
        }
    }

    /// The notes it touches, as the pending check compares them.
    fn keys(&self) -> Vec<String> {
        [Some(&self.note), self.to.as_ref()]
            .into_iter()
            .flatten()
            .map(|id| fold_path(true, id))
            .collect()
    }
}

/// One outbox file.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    id: String,
    origin: String,
    /// `None`: sent with `FLUFFMIND_URL` + `FLUFFMIND_TOKEN`, whose token names its vault.
    vault: Option<String>,
    #[serde(flatten)]
    change: Change,
    attempts: u32,
    last_error: Option<String>,
    status: Status,
    /// Unix seconds.
    created_at: i64,
    /// When its origin last did not answer (unix seconds).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    failed_at: Option<i64>,
    /// The checkout whose `.fluffmind.toml` maps the note (the `--git` fallback).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    repo: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    commit: Option<String>,
    /// The hash of the text a fallback wrote: a replay finding it there is done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    applied: Option<String>,
    /// The conflict copy's note id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    conflict: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    notice: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fallback {
    Git,
    Local,
}

impl Fallback {
    fn name(self) -> &'static str {
        match self {
            Self::Git => "git",
            Self::Local => "local",
        }
    }
}

impl Entry {
    /// The fallbacks offered here, `git` first (R2): never for an entry applied once, or a
    /// change without text of its own.
    fn fallbacks(&self) -> Vec<Fallback> {
        let open = matches!(self.status, Status::Queued | Status::Failed);
        if !open || self.applied.is_some() || !self.change.has_text() {
            return Vec::new();
        }
        let mut offered = Vec::new();
        if self
            .repo
            .as_ref()
            .is_some_and(|repo| repo.join(".git").exists())
        {
            offered.push(Fallback::Git);
        }
        // `http` only to a loopback IP (ADR-025 § 6): the vault lives on this computer.
        if self.origin.starts_with("http://") {
            offered.push(Fallback::Local);
        }
        offered
    }

    /// Not done yet: a new change to its notes waits behind it.
    fn pending(&self) -> bool {
        !matches!(self.status, Status::Conflict | Status::Settled)
    }

    fn same_vault(&self, origin: &str, vault: Option<&str>) -> bool {
        match (self.vault.as_deref(), vault) {
            (Some(a), Some(b)) => a == b,
            (None, None) => self.origin == origin,
            _ => false,
        }
    }
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// `YYYYMMDD-HHMMSS` (UTC), the sync engine's conflict-copy stamp.
fn stamp(secs: i64) -> String {
    let digits: String = crate::agent::iso(secs)[..19]
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    format!("{}-{}", &digits[..8], &digits[8..])
}

/// An entry id: its stamp and 8 random hex digits (a file and a branch name).
fn new_id(secs: i64) -> String {
    let mut bytes = [0u8; 4];
    let _ = getrandom::fill(&mut bytes);
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("{}-{hex}", stamp(secs))
}

fn valid_entry_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn message(exit: &Exit) -> String {
    exit.1["error"].as_str().unwrap_or_default().to_string()
}

/// `<state dir>/fluffmind/outbox`.
pub struct Outbox {
    dir: PathBuf,
}

/// Which entries a flush sends.
#[derive(Clone, Copy)]
pub enum Which<'a> {
    /// The ones waiting (queued or applied): before every `note` command.
    Waiting,
    /// `outbox retry`: failed ones too.
    All,
    One(&'a str),
}

impl Outbox {
    pub fn here() -> Option<Self> {
        crate::writer::state_dir().map(|dir| Self {
            dir: dir.join("fluffmind").join("outbox"),
        })
    }

    fn path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.json"))
    }

    /// `outbox/.lock`, exclusive: one process at a time flushes, applies or drops, so an entry
    /// is never replayed twice nor saved back after another process settled it. `None`: held
    /// elsewhere and `wait` is false.
    fn lock(&self, wait: bool) -> Result<Option<File>, Exit> {
        let path = self.dir.join(".lock");
        let failed = |e: std::io::Error| Exit::config(format!("{}: {e}", path.display()));
        crate::fsio::create_private_dir(&self.dir).map_err(failed)?;
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, crate::fsio::PRIVATE_FILE);
        let file = options.open(&path).map_err(failed)?;
        if wait {
            file.lock().map_err(failed)?;
            return Ok(Some(file));
        }
        match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(failed(e)),
        }
    }

    /// Every readable entry, oldest first.
    fn entries(&self) -> Vec<Entry> {
        let Ok(files) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut entries: Vec<Entry> = files
            .flatten()
            .filter(|f| f.path().extension().is_some_and(|e| e == "json"))
            .filter_map(|f| {
                let parsed = std::fs::read(f.path())
                    .ok()
                    .and_then(|bytes| serde_json::from_slice::<Entry>(&bytes).ok())
                    .filter(|entry| valid_entry_id(&entry.id));
                if parsed.is_none() {
                    super::warn(&format!(
                        "{}: not an outbox entry, skipped",
                        f.path().display()
                    ));
                }
                parsed
            })
            .collect();
        entries.sort_by(|a, b| (a.created_at, &a.id).cmp(&(b.created_at, &b.id)));
        entries
    }

    fn load(&self, id: &str) -> Result<Entry, Exit> {
        let missing = || {
            Exit(
                BUSINESS,
                json!({ "error": format!("No outbox entry {id:?}: `fluffmind outbox list`") }),
            )
        };
        if !valid_entry_id(id) {
            return Err(missing());
        }
        let bytes = std::fs::read(self.path(id)).map_err(|_| missing())?;
        serde_json::from_slice(&bytes)
            .map_err(|e| Exit::config(format!("{}: {e}", self.path(id).display())))
    }

    fn save(&self, entry: &Entry) -> Result<PathBuf, Exit> {
        let path = self.path(&entry.id);
        let bytes = serde_json::to_vec_pretty(entry).map_err(|e| Exit::config(e.to_string()))?;
        crate::fsio::write_private(&path, &bytes)
            .map_err(|e| Exit::config(format!("Cannot write {}: {e}", path.display())))?;
        Ok(path)
    }

    /// A new entry, within the caps (else `outbox-full`, nothing written).
    fn add(&self, entry: &Entry) -> Result<PathBuf, Exit> {
        let bytes = serde_json::to_vec_pretty(entry).map_err(|e| Exit::config(e.to_string()))?;
        let (count, total) = std::fs::read_dir(&self.dir)
            .map(|files| {
                files
                    .flatten()
                    .filter(|f| f.path().extension().is_some_and(|e| e == "json"))
                    .fold((0, 0), |(n, size), f| {
                        (n + 1, size + f.metadata().map_or(0, |m| m.len()))
                    })
            })
            .unwrap_or((0, 0));
        let size = bytes.len() as u64;
        if size > MAX_ENTRY || count >= MAX_ENTRIES || total + size > MAX_TOTAL {
            return Err(Exit(
                CONFIG,
                json!({
                    "error": format!("The outbox ({}) is full ({MAX_ENTRIES} entries, 256 MiB, 16 MiB each): nothing was kept. `fluffmind outbox list`, then retry or drop entries", self.dir.display()),
                    "reason": "outbox-full",
                }),
            ));
        }
        self.save(entry)
    }

    /// `Err(4 pending)` when an entry for one of the change's notes still waits.
    fn pending(&self, server: &Server, change: &Change) -> Result<(), Exit> {
        let keys = change.keys();
        let waiting = self.entries().into_iter().find(|entry| {
            entry.pending()
                && entry.same_vault(&server.origin, server.vault.as_deref())
                && entry.change.keys().iter().any(|k| keys.contains(k))
        });
        match waiting {
            None => Ok(()),
            Some(entry) => Err(Exit(
                QUEUED,
                json!({
                    "error": format!(
                        "This change was NOT kept: an earlier change to {} waits in the outbox ({}). Run this one again once that one is sent (`fluffmind outbox retry {}`) or dropped (`fluffmind outbox drop {}`)",
                        entry.change.note, entry.id, entry.id, entry.id
                    ),
                    "reason": "pending",
                    "kept": false,
                    "queued": entry.id,
                    "path": self.path(&entry.id).display().to_string(),
                }),
            )),
        }
    }

    /// Keeps `change` after the outage `outage`: the exit-4 answer, or why it could not be kept.
    fn queue(
        &self,
        server: &Server,
        change: Change,
        mapping: Option<&Mapping>,
        outage: &Exit,
    ) -> Result<Exit, Exit> {
        let created_at = now();
        // The checkout mapping this vault, when the note is under its folder.
        let repo = mapping
            .filter(|m| server.vault.is_some() && m.vault == server.vault)
            .filter(|m| m.folder.is_empty() || change.note.starts_with(&format!("{}/", m.folder)))
            .and_then(|m| m.file.parent())
            .map(Path::to_path_buf);
        let entry = Entry {
            id: new_id(created_at),
            origin: server.origin.clone(),
            vault: server.vault.clone(),
            change,
            attempts: RETRY_SECS.len() as u32 + 1,
            last_error: Some(message(outage)),
            status: Status::Queued,
            created_at,
            failed_at: Some(created_at),
            repo,
            branch: None,
            commit: None,
            applied: None,
            conflict: None,
            notice: None,
        };
        let path = self.add(&entry)?;
        let fallbacks = entry.fallbacks();
        let id = &entry.id;
        let mut error = format!(
            "{} does not answer: the change waits in the outbox and is sent again before each later command. `fluffmind outbox retry {id}` sends it now, `fluffmind outbox drop {id}` forgets it",
            server.origin
        );
        for fallback in &fallbacks {
            error.push_str(&match fallback {
                Fallback::Git => format!("; the user may run `fluffmind outbox apply {id} --git` (a commit on a local branch of its own, never pushed)"),
                Fallback::Local => format!("; the user may run `fluffmind outbox apply {id} --local` (writes the vault folder on this computer)"),
            });
        }
        Ok(Exit(
            QUEUED,
            json!({
                "error": error,
                "reason": "queued",
                "kept": true,
                "queued": id,
                "path": path.display().to_string(),
                "fallbacks": fallbacks.iter().map(|f| f.name()).collect::<Vec<_>>(),
            }),
        ))
    }

    /// Sends entries again, oldest first, under the outbox lock (`Waiting`: skipped while another
    /// process holds it); an origin that does not answer is skipped for the rest of the run.
    /// `Waiting` also skips an origin other than `current` (the command's own) that failed in the
    /// last `QUIET_SECS`.
    pub async fn flush(&self, which: Which<'_>, current: Option<&str>) -> Result<(), Exit> {
        // No outbox yet: nothing to send, and nothing is created.
        if !self.dir.is_dir() {
            return Ok(());
        }
        let waiting = matches!(which, Which::Waiting);
        let Some(_lock) = self.lock(!waiting)? else {
            return Ok(());
        };
        let env = process_env_target().ok().flatten();
        let stored = credentials_file()
            .and_then(|path| load_credentials(&path).ok())
            .unwrap_or_default();
        let mut down: Vec<String> = Vec::new();
        for mut entry in self.entries() {
            let wanted = match which {
                Which::Waiting => matches!(
                    entry.status,
                    Status::Queued | Status::AppliedGit | Status::AppliedLocal
                ),
                Which::All => entry.pending(),
                Which::One(id) => entry.id == id && entry.pending(),
            };
            let quiet = waiting
                && current != Some(entry.origin.as_str())
                && entry.failed_at.is_some_and(|at| now() - at < QUIET_SECS);
            if !wanted || quiet || down.contains(&entry.origin) {
                continue;
            }
            let Some(server) = target(&entry, env.as_ref(), &stored) else {
                if matches!(which, Which::One(_)) {
                    entry.last_error = Some(format!(
                        "No agent token stored for vault {} on {}: `fluffmind agent login`, or Settings → Agents",
                        entry.vault.as_deref().unwrap_or("(FLUFFMIND_TOKEN's)"),
                        entry.origin
                    ));
                    let _ = self.save(&entry);
                }
                continue;
            };
            let replayed = within(FLUSH_ENTRY, &entry.origin, replay(&server, &entry)).await;
            let (id, note) = (entry.id.clone(), entry.change.note.clone());
            match replayed {
                Err(outage) => {
                    entry.attempts += 1;
                    entry.last_error = Some(message(&outage));
                    entry.failed_at = Some(now());
                    down.push(entry.origin.clone());
                }
                Ok(Replayed::Done) => {
                    entry.status = Status::Settled;
                    entry.last_error = None;
                    settle_branch(&mut entry);
                    if let Some(notice) = &entry.notice {
                        warn(&format!(
                            "Outbox entry {id} ({note}) is in Fluffmind. {notice}"
                        ));
                    }
                }
                Ok(Replayed::Copied(copy)) => {
                    warn(&format!("Outbox entry {id}: {note} changed in Fluffmind since the agent read it; the agent's text is kept next to it as {copy}: merge them, then `fluffmind outbox drop {id}`"));
                    entry.status = Status::Conflict;
                    entry.last_error = None;
                    entry.conflict = Some(copy);
                    settle_branch(&mut entry);
                }
                Ok(Replayed::Dropped(exit)) => {
                    warn(&format!("Outbox entry {id}: `note restore` of {note} was refused on replay ({}): {}. The entry is dropped; the version stays in the note's history: read the note and restore again", exit.1["reason"].as_str().unwrap_or_default(), message(&exit)));
                    entry.status = Status::Settled;
                }
                Ok(Replayed::Refused(exit)) => {
                    entry.last_error = Some(message(&exit));
                    // A permission state (A6) waits for the user to fix it; any other refusal
                    // would come back the same.
                    if exit.0 != CONFIG {
                        warn(&format!("Outbox entry {id} ({note}) was refused: {}. `fluffmind outbox retry {id}` or `fluffmind outbox drop {id}`", message(&exit)));
                        entry.status = Status::Failed;
                    }
                }
            }
            let done = entry.status == Status::Settled && entry.notice.is_none();
            let _ = match done {
                true => std::fs::remove_file(self.path(&entry.id))
                    .map_err(|e| Exit::config(e.to_string())),
                false => self.save(&entry).map(|_| ()),
            };
        }
        Ok(())
    }

    fn listed(&self, entry: &Entry, now: i64) -> Value {
        let old = now - entry.created_at > OLD_SECS;
        let mut notice = entry.notice.clone();
        if old && entry.pending() {
            notice = Some(format!(
                "Older than 30 days: retry, apply or drop it (the CLI never removes it){}",
                notice.map_or(String::new(), |n| format!(". {n}"))
            ));
        }
        json!({
            "id": entry.id,
            "path": self.path(&entry.id).display().to_string(),
            "status": entry.status,
            "op": entry.change.op,
            "origin": entry.origin,
            "vault": entry.vault,
            "note": entry.change.note,
            "to": entry.change.to,
            "version": entry.change.version,
            "attempts": entry.attempts,
            "lastError": entry.last_error,
            "createdAt": crate::agent::iso(entry.created_at),
            "old": old,
            "fallbacks": entry.fallbacks().iter().map(|f| f.name()).collect::<Vec<_>>(),
            "branch": entry.branch,
            "conflict": entry.conflict,
            "notice": notice,
        })
    }

    fn list(&self) -> Value {
        let now = now();
        let entries: Vec<Value> = self.entries().iter().map(|e| self.listed(e, now)).collect();
        json!({ "outbox": self.dir.display().to_string(), "entries": entries })
    }
}

/// `future` within `limit`; past it, an outage (`timeout`) of `origin`.
async fn within<T>(
    limit: Duration,
    origin: &str,
    future: impl Future<Output = Result<T, Exit>>,
) -> Result<T, Exit> {
    tokio::time::timeout(limit, future)
        .await
        .unwrap_or_else(|_| {
            Err(Exit::network(
                format!("{origin} answered too slowly"),
                "timeout",
            ))
        })
}

/// `change`'s request, again after 1 s, 2 s and 4 s while the target is out, all within
/// `RETRY_BUDGET` (each attempt within `ATTEMPT`). Before sending it again, the note is read: an
/// attempt whose answer never came back (a timeout, a gateway's 504) may have landed, and is
/// then never sent twice. `Err`: still out.
async fn attempt_retrying(server: &Server, change: &Change) -> Result<Outcome, Exit> {
    let (method, path, body) = change.request();
    let started = Instant::now();
    let left = || RETRY_BUDGET.saturating_sub(started.elapsed()).min(ATTEMPT);
    let origin = server.origin.as_str();
    let mut waits = RETRY_SECS.iter().map(|secs| Duration::from_secs(*secs));
    loop {
        let sent = server.attempt(method.clone(), &path, Some(&body));
        let outage = match within(left(), origin, sent).await {
            Ok(outcome) => return Ok(outcome),
            Err(outage) => outage,
        };
        match waits.next() {
            Some(wait) if started.elapsed() + wait < RETRY_BUDGET => tokio::time::sleep(wait).await,
            _ => return Err(outage),
        }
        if let Ok(true) = within(left(), origin, landed(server, change, None)).await {
            let mut answer =
                json!({ "id": change.to.as_ref().unwrap_or(&change.note), "landed": true });
            if let Some(text) = &change.text {
                answer["contentHash"] = json!(content_hash(text));
            }
            return Ok(Ok(answer));
        }
    }
}

/// A `note` change: sent (retried through an outage), else kept in the outbox (exit 4). A note
/// with an entry waiting is refused (exit 4 `pending`) before anything is sent.
pub async fn send(
    server: &Server,
    outbox: Option<&Outbox>,
    change: Change,
    mapping: Option<&Mapping>,
) -> Outcome {
    if let Some(outbox) = outbox {
        outbox.pending(server, &change)?;
    }
    match attempt_retrying(server, &change).await {
        Ok(outcome) => outcome,
        // No state dir: nowhere to keep it, the outage as it is.
        Err(outage) => match outbox {
            Some(outbox) => Err(outbox
                .queue(server, change, mapping, &outage)
                .unwrap_or_else(|e| e)),
            None => Err(outage),
        },
    }
}

/// The server and token an entry goes to: the stored credential of its origin + vault, or the
/// environment's pair for its origin.
fn target(entry: &Entry, env: Option<&(String, String)>, stored: &Credentials) -> Option<Server> {
    let (token, service) = match &entry.vault {
        Some(vault) => {
            let found = stored.find(&entry.origin, vault)?;
            (found.token.clone(), found.service)
        }
        None => {
            let (_, token) = env.filter(|(origin, _)| *origin == entry.origin)?;
            (token.clone(), None)
        }
    };
    Some(Server {
        client: client(&entry.origin).ok()?,
        origin: entry.origin.clone(),
        token,
        vault: entry.vault.clone(),
        service,
    })
}

enum Replayed {
    Done,
    /// The agent's text kept as this conflict copy.
    Copied(String),
    /// A restore answered 409: nothing of it to keep.
    Dropped(Exit),
    Refused(Exit),
}

/// The note already as `change` leaves it: the text (`applied`, the hash a fallback wrote, else
/// the change's text), a patch's keys, a move's target there and its source gone, a restore's
/// version text. `Err`: an outage.
async fn landed(server: &Server, change: &Change, applied: Option<&str>) -> Result<bool, Exit> {
    let read = |id: &str| {
        let path = note_path(id, None);
        async move { server.attempt(Method::GET, &path, None).await }
    };
    if let (Op::Move, Some(to)) = (change.op, &change.to) {
        return Ok(read(to).await?.is_ok() && read(&change.note).await?.is_err());
    }
    let Ok(note) = read(&change.note).await? else {
        return Ok(false);
    };
    if let Some(version) = change.version {
        // By the version's hash: a restore may add no version of its own (ADR-036 § 4).
        // shortcut: the newest page only (100); an older one is sent again and answers 409.
        let path = agent_path(&["versions"], &[("id", &change.note)]);
        let Ok(page) = server.attempt(Method::GET, &path, None).await? else {
            return Ok(false);
        };
        return Ok(page["versions"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|v| v["id"] == version && v["hash"] == note["contentHash"]));
    }
    let text_hash = change.text.as_deref().map(content_hash);
    if let Some(hash) = applied.map(str::to_string).or(text_hash) {
        return Ok(note["contentHash"] == hash.as_str());
    }
    let keys = &note["frontmatter"];
    Ok(change.op == Op::Patch
        && change.set.iter().flatten().all(|(k, v)| keys[k] == *v)
        && change.unset.iter().all(|k| keys.get(k).is_none()))
}

/// One entry through Fluffmind, with its base hash. `Err`: an outage.
async fn replay(server: &Server, entry: &Entry) -> Result<Replayed, Exit> {
    let change = &entry.change;
    let applied = entry.applied.as_deref();
    if landed(server, change, applied).await? {
        return Ok(Replayed::Done);
    }
    let (method, path, body) = change.request();
    let exit = match server.attempt(method, &path, Some(&body)).await? {
        Ok(_) => return Ok(Replayed::Done),
        Err(exit) => exit,
    };
    let stale = matches!(
        exit.1["reason"].as_str(),
        Some("conflict" | "gone" | "exists")
    );
    if stale && change.op == Op::Restore {
        return Ok(Replayed::Dropped(exit));
    }
    let Some(text) = change
        .text
        .as_ref()
        .filter(|_| stale && change.op != Op::Move)
    else {
        return Ok(Replayed::Refused(exit));
    };
    // The 409 may be this very text, landed since the first read (another writer): no copy.
    if landed(server, change, applied).await? {
        return Ok(Replayed::Done);
    }
    let copy = format!("{}.conflict-agent-{}", change.note, stamp(now()));
    let body = json!({ "id": copy, "content": text });
    Ok(
        match server
            .attempt(Method::POST, &agent_path(&["notes"], &[]), Some(&body))
            .await?
        {
            Ok(_) => Replayed::Copied(copy),
            Err(exit) => Replayed::Refused(exit),
        },
    )
}

// --- Git fallback ----------------------------------------------------------------------------

/// `git -C repo <args>` (with `index` as its index, `input` on stdin): stdout, else stderr.
fn git(
    repo: &Path,
    args: &[&str],
    index: Option<&Path>,
    input: Option<&[u8]>,
) -> Result<String, String> {
    use std::io::Write as _;
    use std::process::{Command, Stdio};
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(repo)
        .args(args)
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(index) = index {
        command.env("GIT_INDEX_FILE", index);
    }
    let mut child = command.spawn().map_err(|e| format!("git: {e}"))?;
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        stdin.write_all(input).map_err(|e| format!("git: {e}"))?;
    }
    let output = child.wait_with_output().map_err(|e| format!("git: {e}"))?;
    match output.status.success() {
        true => String::from_utf8(output.stdout)
            .map_err(|_| "git answered bytes that are not UTF-8 text".into()),
        false => Err(format!(
            "git {}: {}",
            args.first().unwrap_or(&""),
            String::from_utf8_lossy(&output.stderr).trim()
        )),
    }
}

/// `origin/<default>` (its `origin/HEAD`), else the local default branch.
fn default_branch(repo: &Path) -> Result<String, String> {
    if let Ok(head) = git(
        repo,
        &["symbolic-ref", "-q", "refs/remotes/origin/HEAD"],
        None,
        None,
    ) {
        return Ok(head.trim().to_string());
    }
    let configured = git(repo, &["config", "--get", "init.defaultBranch"], None, None).ok();
    let names = configured
        .iter()
        .map(|n| n.trim())
        .chain(["main", "master"]);
    for name in names {
        let branch = format!("refs/heads/{name}");
        if git(repo, &["rev-parse", "--verify", "-q", &branch], None, None).is_ok() {
            return Ok(branch);
        }
    }
    Err("no default branch: neither origin/HEAD nor a local main or master".into())
}

/// The text committed on `fluffmind-outbox/<entry>`: one commit on the default branch's tip
/// changing only the mapped path, made with plumbing on a temporary index (the user's branch,
/// index and working tree are never read nor written). Never pushed.
fn apply_git(dir: &Path, entry: &mut Entry) -> Result<Value, Exit> {
    let failed = |e: String| Exit(BUSINESS, json!({ "error": e, "reason": "git" }));
    let repo = entry
        .repo
        .clone()
        .ok_or_else(|| failed("No checkout".into()))?;
    let path = format!("{}.md", entry.change.note);
    let base_ref = default_branch(&repo).map_err(failed)?;
    let base = git(
        &repo,
        &["rev-parse", "--verify", &format!("{base_ref}^{{commit}}")],
        None,
        None,
    )
    .map_err(failed)?
    .trim()
    .to_string();
    let text = match entry.change.op {
        Op::Patch => {
            let raw = git(
                &repo,
                &["cat-file", "blob", &format!("{base}:{path}")],
                None,
                None,
            )
            .map_err(|e| failed(format!("{path} is not on {base_ref}: {e}")))?;
            let set = entry.change.set.clone().unwrap_or_default();
            patch_text(&raw, &set, &entry.change.unset).map_err(|e| failed(e.message()))?
        }
        _ => entry.change.text.clone().unwrap_or_default(),
    };
    let branch = format!("{BRANCH_PREFIX}{}", entry.id);
    let base_hash = entry.change.base.as_deref().unwrap_or("none");
    let message = format!(
        "fluffmind outbox: {} {}\n\nKept while Fluffmind did not answer; replayed through it, then this branch is deleted.\n\nFluffmind-Outbox: {} base={base_hash}\n",
        json!(entry.change.op).as_str().unwrap_or_default(),
        entry.change.note,
        entry.id
    );
    let index = dir.join(format!("{}.index.tmp", entry.id));
    let commit = (|| {
        let index = Some(index.as_path());
        git(&repo, &["read-tree", &base], index, None)?;
        let blob = git(
            &repo,
            &["hash-object", "-w", "--stdin"],
            None,
            Some(text.as_bytes()),
        )?;
        let info = format!("100644,{},{path}", blob.trim());
        git(
            &repo,
            &["update-index", "--add", "--cacheinfo", &info],
            index,
            None,
        )?;
        let tree = git(&repo, &["write-tree"], index, None)?;
        let commit = git(
            &repo,
            &["commit-tree", tree.trim(), "-p", &base, "-F", "-"],
            None,
            Some(message.as_bytes()),
        )?;
        let commit = commit.trim().to_string();
        // `create`: refused when the branch exists.
        let update = format!("create refs/heads/{branch} {commit}\n");
        git(
            &repo,
            &["update-ref", "--stdin"],
            None,
            Some(update.as_bytes()),
        )?;
        Ok::<_, String>(commit)
    })();
    let _ = std::fs::remove_file(&index);
    let commit = commit.map_err(failed)?;
    entry.applied = Some(content_hash(&text));
    if entry.change.op == Op::Patch {
        entry.change.text = Some(text);
    }
    entry.status = Status::AppliedGit;
    entry.branch = Some(branch.clone());
    entry.commit = Some(commit.clone());
    Ok(
        json!({ "branch": branch, "commit": commit, "repo": repo.display().to_string(), "path": path }),
    )
}

/// Deletes the entry's fallback branch while it still points at the fallback commit; a branch
/// moved by the user is kept, a pushed one named (the CLI never touches a remote).
fn settle_branch(entry: &mut Entry) {
    let (Some(repo), Some(branch), Some(commit)) = (&entry.repo, &entry.branch, &entry.commit)
    else {
        return;
    };
    let local = format!("refs/heads/{branch}");
    let exists = git(repo, &["rev-parse", "--verify", "-q", &local], None, None).is_ok();
    let kept = exists && git(repo, &["update-ref", "-d", &local, commit], None, None).is_err();
    let pushed = git(
        repo,
        &["for-each-ref", "--format=%(refname)", "refs/remotes/"],
        None,
        None,
    )
    .is_ok_and(|refs| refs.lines().any(|r| r.ends_with(&format!("/{branch}"))));
    entry.notice = match (kept, pushed) {
        (_, true) => Some(format!("The branch {branch} was pushed: close its pull request and delete the remote branch (the CLI never touches a remote){}", if kept { ", then the local one" } else { "" })),
        (true, false) => Some(format!("The local branch {branch} was moved since the fallback commit, so it was kept: delete it once you no longer need it")),
        (false, false) => None,
    };
}

// --- Local fallback --------------------------------------------------------------------------

fn vault_error(error: VaultError) -> Exit {
    let reason = match &error {
        VaultError::Refused(_, reason, _) => Some(*reason),
        VaultError::Stale(_) => Some("conflict"),
        _ => None,
    };
    Exit(
        BUSINESS,
        json!({ "error": error.message(), "reason": reason }),
    )
}

/// The vault folder of this computer (the data dir's `fluffmind.toml`, typed by the user), under
/// A1's folder lock (held: the instance is up, refused), through the server's `Vault` guards,
/// over the base hash.
async fn apply_local(entry: &mut Entry, data_dir: Option<PathBuf>) -> Result<Value, Exit> {
    let vault_id = entry.vault.clone().ok_or_else(|| {
        Exit::config("This entry was sent with FLUFFMIND_TOKEN: its vault is unknown here, so it can only wait or be dropped")
    })?;
    let data_dir = data_dir
        .or_else(|| dirs::home_dir().map(|home| home.join(".fluffmind")))
        .ok_or_else(|| Exit::config("Set --data-dir or FLUFFMIND_DATA_DIR"))?;
    let vault_entry = crate::config::load_entries(&data_dir)
        .map_err(Exit::config)?
        .into_iter()
        .find(|e| e.id == vault_id)
        .ok_or_else(|| {
            Exit::config(format!(
                "Vault {vault_id} is not in {}: give --data-dir of the Fluffmind that holds it",
                data_dir.join("fluffmind.toml").display()
            ))
        })?;
    let root = std::fs::canonicalize(&vault_entry.path)
        .map_err(|e| Exit::config(format!("Vault {}: {e}", vault_entry.path.display())))?;
    let locks = crate::writer::FolderLocks::new("fluffmind outbox apply --local".into());
    // The lock first, on its own: only another process holding the folder is `vault-in-use`
    // (`Vault::open` then shares this process's lock).
    let _held = match &locks {
        Some(locks) => locks.acquire(&root).map_err(|e| {
            Exit(
                CONFIG,
                json!({
                    "error": format!("{e}: `fluffmind outbox retry {}` sends it through it", entry.id),
                    "reason": "vault-in-use",
                }),
            )
        })?,
        None => None,
    };
    let vault = Vault::open(
        &root,
        vault_entry.content_roots.clone(),
        MoveOptions::default(),
        locks.as_ref(),
    )
    .map_err(Exit::config)?;
    let change = &entry.change;
    let file = vault_entry.path.join(format!("{}.md", change.note));
    let note = change.note.as_str();
    let text = change.text.clone().unwrap_or_default();
    let written = match change.op {
        Op::Write => vault
            // No server here: no version store either.
            .write_note(note, &text, change.base.as_deref(), &Actor::INSTANCE)
            .await
            .map(|(_, raw)| raw),
        Op::Create => {
            let save = Save {
                body: &text,
                frontmatter: None,
                frontmatter_text: None,
                expected_hash: None,
                create_only: true,
            };
            vault
                .save_note(note, save, &Actor::INSTANCE)
                .await
                .map(|(_, raw)| raw)
        }
        Op::Patch => {
            let set = change.set.clone().unwrap_or_default();
            let base = change.base.as_deref().unwrap_or_default();
            vault
                .patch_frontmatter(note, &set, &change.unset, base, &Actor::INSTANCE)
                .await
        }
        Op::Move | Op::Restore => {
            return Err(Exit::config("A move or a restore has no local fallback"))
        }
    }
    .map_err(vault_error)?;
    entry.applied = Some(content_hash(&written));
    if entry.change.op == Op::Patch {
        entry.change.text = Some(written);
    }
    entry.status = Status::AppliedLocal;
    Ok(json!({ "vault": vault_id, "file": file.display().to_string() }))
}

// --- `fluffmind outbox` ----------------------------------------------------------------------

/// Changes `fluffmind note` kept while Fluffmind did not answer (`<state dir>/fluffmind/outbox`)
#[derive(Args, Debug)]
pub struct OutboxArgs {
    #[command(subcommand)]
    command: OutboxCommand,
    /// Indent the JSON answer
    #[arg(long, global = true)]
    pretty: bool,
}

#[derive(Subcommand, Debug)]
enum OutboxCommand {
    /// Every entry: status, last error, the fallbacks offered, what to do
    List,
    /// Send the waiting entries to Fluffmind now (failed ones too), or this one
    Retry { id: Option<String> },
    /// Forget an entry (and its fallback branch while it still points at its commit)
    Drop { id: String },
    /// Apply an entry without Fluffmind, on your command only (asks first, unless --yes)
    Apply(ApplyArgs),
}

#[derive(Args, Debug)]
#[command(group(ArgGroup::new("how").required(true).args(["git", "local"])))]
struct ApplyArgs {
    id: String,
    /// Commit it on a local branch `fluffmind-outbox/<id>` of the mapped checkout (never pushed;
    /// deleted once Fluffmind has the change)
    #[arg(long)]
    git: bool,
    /// Write it in the vault folder on this computer (Fluffmind must not be running on it)
    #[arg(long)]
    local: bool,
    /// Do not ask for confirmation
    #[arg(long)]
    yes: bool,
    /// With --local: directory holding fluffmind.toml [default: ~/.fluffmind]
    #[arg(long, env = "FLUFFMIND_DATA_DIR")]
    data_dir: Option<PathBuf>,
}

pub async fn outbox(args: OutboxArgs) -> std::process::ExitCode {
    finish(run(args.command).await, args.pretty)
}

/// `entry` when `how` is offered for it (`Entry::fallbacks`), else why not.
fn offered(entry: Entry, how: Fallback) -> Result<Entry, Exit> {
    if entry.fallbacks().contains(&how) {
        return Ok(entry);
    }
    if entry.change.op == Op::Restore {
        return Err(Exit(
            CONFIG,
            json!({
                "error": format!("--{} cannot apply a restore: the version is on the server. `fluffmind outbox retry {}` sends it", how.name(), entry.id),
                "reason": "needs-server",
            }),
        ));
    }
    let why = if !entry.change.has_text() {
        "a template create or a move carries no text of its own: it waits for Fluffmind (retry) or is dropped"
    } else if !matches!(entry.status, Status::Queued | Status::Failed) || entry.applied.is_some() {
        "it was applied or settled already"
    } else if how == Fallback::Git {
        "it was not made in a checkout of the repository whose .fluffmind.toml maps the note"
    } else {
        "its vault is not served from this computer"
    };
    Err(Exit(
        BUSINESS,
        json!({ "error": format!("--{} is not offered for {}: {why}", how.name(), entry.id), "reason": "no-fallback" }),
    ))
}

/// A yes on stdin (the question on a terminal only: stderr carries JSON otherwise).
fn confirm(question: &str) -> Result<(), Exit> {
    use std::io::IsTerminal;
    if std::io::stdin().is_terminal() {
        eprint!("{question} [y/N] ");
    }
    let mut line = String::new();
    let _ = std::io::stdin().read_line(&mut line);
    match line.trim().to_ascii_lowercase().as_str() {
        "y" | "yes" => Ok(()),
        _ => Err(Exit(
            BUSINESS,
            json!({ "error": "Not confirmed: nothing was done (--yes skips the question)", "reason": "not-confirmed" }),
        )),
    }
}

async fn run(command: OutboxCommand) -> Outcome {
    let outbox =
        Outbox::here().ok_or_else(|| Exit::config("No state directory (HOME is not set)"))?;
    match command {
        OutboxCommand::List => Ok(outbox.list()),
        OutboxCommand::Retry { id } => {
            match &id {
                Some(id) => {
                    outbox.load(id)?;
                    outbox.flush(Which::One(id), None).await?;
                }
                None => outbox.flush(Which::All, None).await?,
            }
            Ok(outbox.list())
        }
        OutboxCommand::Drop { id } => {
            outbox.load(&id)?;
            let _lock = outbox.lock(true)?;
            let mut entry = outbox.load(&id)?;
            if entry.status != Status::Settled {
                settle_branch(&mut entry);
            }
            std::fs::remove_file(outbox.path(&id)).map_err(|e| {
                Exit::config(format!("Cannot remove {}: {e}", outbox.path(&id).display()))
            })?;
            Ok(json!({ "dropped": id, "notice": entry.notice }))
        }
        OutboxCommand::Apply(apply) => {
            let how = if apply.git {
                Fallback::Git
            } else {
                Fallback::Local
            };
            let entry = offered(outbox.load(&apply.id)?, how)?;
            // The file was written by this user, but it is read back as data: the same guard.
            check_id(&entry.change.note, "Note id")?;
            if !apply.yes {
                confirm(&match how {
                    Fallback::Git => format!(
                        "Commit {} on a new local branch {BRANCH_PREFIX}{} (never pushed)?",
                        entry.change.note, entry.id
                    ),
                    Fallback::Local => format!(
                        "Write {} in the vault folder on this computer?",
                        entry.change.note
                    ),
                })?;
            }
            // Read again under the lock: a flush may have settled it while the user answered.
            let _lock = outbox.lock(true)?;
            let mut entry = offered(outbox.load(&apply.id)?, how)?;
            let mut answer = match how {
                Fallback::Git => apply_git(&outbox.dir, &mut entry)?,
                Fallback::Local => apply_local(&mut entry, apply.data_dir).await?,
            };
            entry.last_error = None;
            outbox.save(&entry)?;
            answer["id"] = json!(entry.id);
            answer["status"] = json!(entry.status);
            Ok(answer)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_and_ids_name_files_and_branches() {
        assert_eq!(stamp(0), "19700101-000000");
        assert_eq!(stamp(365 * 86_400 + 3_661), "19710101-010101");
        let id = new_id(0);
        assert!(id.starts_with("19700101-000000-") && id.len() == 24, "{id}");
        assert!(valid_entry_id(&id));
        for bad in ["", "../x", "a/b", "a.json", &"a".repeat(65)] {
            assert!(!valid_entry_id(bad), "{bad}");
        }
    }

    /// One process (here: one open file) at a time holds the outbox; a flush that cannot get it
    /// skips, the user's commands wait.
    #[test]
    fn the_outbox_lock_is_exclusive() {
        let dir = tempfile::tempdir().unwrap();
        let outbox = Outbox {
            dir: dir.path().join("outbox"),
        };
        let held = outbox.lock(false).unwrap();
        assert!(held.is_some());
        assert!(
            outbox.lock(false).unwrap().is_none(),
            "held elsewhere: skipped"
        );
        drop(held);
        assert!(outbox.lock(true).unwrap().is_some());
    }

    #[test]
    fn a_pending_change_is_keyed_on_the_folded_note() {
        let mut a = Change::new(Op::Move, "docs/A");
        a.to = Some("Archive/Ä".into());
        let b = Change::new(Op::Write, "docs/a");
        // NFD `A` + combining diaeresis folds as NFC `ä`.
        let c = Change::new(Op::Patch, "archive/A\u{308}");
        assert!(b.keys().iter().any(|k| a.keys().contains(k)));
        assert!(c.keys().iter().any(|k| a.keys().contains(k)));
        assert!(!Change::new(Op::Write, "docs/b")
            .keys()
            .iter()
            .any(|k| a.keys().contains(k)));
    }

    #[test]
    fn requests_match_the_agent_api() {
        let mut write = Change::new(Op::Write, "a b").base(&"0".repeat(64));
        write.text = Some("x".into());
        let (method, path, body) = write.request();
        assert_eq!(
            (method, path.as_str()),
            (Method::PUT, "/api/agent/notes/a%20b")
        );
        assert_eq!(
            body,
            json!({ "content": "x", "expectedContentHash": "0".repeat(64) })
        );
        let mut create = Change::new(Op::Create, "n");
        create.template = Some("card".into());
        assert_eq!(create.request().2, json!({ "id": "n", "template": "card" }));
        assert!(!create.has_text());
        let mut patch = Change::new(Op::Patch, "n").base("h");
        patch.unset = vec!["k".into()];
        assert_eq!(patch.request().1, "/api/agent/notes/n/frontmatter");
        assert_eq!(
            patch.request().2,
            json!({ "set": {}, "unset": ["k"], "expectedContentHash": "h" })
        );
        let mut moved = Change::new(Op::Move, "n");
        moved.to = Some("m".into());
        assert_eq!(moved.request().2, json!({ "to": "m" }));
        assert!(!moved.has_text());
    }
}
