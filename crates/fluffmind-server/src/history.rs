//! The version store (ADR-036 § 1–5, 8): `history.db` next to `fluffmind.db`, a version of a
//! note each time an author's writing session on it ends (`session.rs`), and the text a write
//! replaces when the store has not seen it.
//!
//! One thread per instance owns the database, fed by a bounded channel: a write sends what it
//! replaced after the file is on disk and never waits (a full queue drops the operation and
//! logs it). Trash entries (tables `trash`, `trash_file`) are written by a later slice; pruning
//! already honors them.

use std::collections::VecDeque;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};
use sha2::{Digest, Sha256};
use tokio::sync::{oneshot, Mutex};

use crate::snapshot::{Actor, Author, Identities};
use crate::vault::fold_path;

/// Operations waiting for the store; each may hold a note's replaced text.
const QUEUE: usize = 1024;
/// A note over this size gets no version.
const MAX_VERSION_BYTES: u64 = 16 * 1024 * 1024;
/// How often old versions are pruned.
pub(crate) const PRUNE_EVERY: Duration = Duration::from_secs(60 * 60);
const DAY: i64 = 24 * 60 * 60;

const MIGRATIONS: [&str; 10] = [
    "CREATE TABLE blob (hash TEXT PRIMARY KEY, size INTEGER NOT NULL, data BLOB NOT NULL)",
    "CREATE TABLE vault (id INTEGER PRIMARY KEY, vault_id TEXT NOT NULL, root TEXT NOT NULL, UNIQUE (vault_id, root))",
    "CREATE TABLE note (id INTEGER PRIMARY KEY, vault INTEGER NOT NULL REFERENCES vault(id), path TEXT NOT NULL, key TEXT NOT NULL, deleted INTEGER NOT NULL DEFAULT 0, written_hash TEXT, written_by TEXT, written_via TEXT)",
    "CREATE INDEX note_key ON note (vault, key)",
    "CREATE TABLE pending (author TEXT NOT NULL, note INTEGER NOT NULL REFERENCES note(id), PRIMARY KEY (author, note))",
    "CREATE TABLE version (id INTEGER PRIMARY KEY AUTOINCREMENT, note INTEGER NOT NULL REFERENCES note(id), at INTEGER NOT NULL, author_user INTEGER, author_name TEXT, via TEXT NOT NULL, hash TEXT NOT NULL, size INTEGER NOT NULL, label TEXT)",
    "CREATE INDEX version_note ON version (note, id)",
    "CREATE INDEX version_hash ON version (hash)",
    "CREATE TABLE trash (id INTEGER PRIMARY KEY AUTOINCREMENT, vault INTEGER NOT NULL REFERENCES vault(id), kind TEXT NOT NULL, path TEXT NOT NULL, at INTEGER NOT NULL, by_user INTEGER, by_name TEXT, via TEXT, files INTEGER NOT NULL, size INTEGER NOT NULL)",
    "CREATE TABLE trash_file (trash INTEGER NOT NULL REFERENCES trash(id) ON DELETE CASCADE, path TEXT NOT NULL, hash TEXT NOT NULL, note INTEGER REFERENCES note(id))",
];

/// What the store needs to know of one open vault.
pub(crate) struct VaultCtx {
    pub(crate) id: String,
    /// Canonical: with `id`, what a history belongs to.
    pub(crate) root: PathBuf,
    pub(crate) folds_case: bool,
    /// The vault's write lock.
    pub(crate) lock: Arc<Mutex<()>>,
    /// Who a version names.
    pub(crate) identities: Identities,
}

enum Op {
    /// An app write of a note, sent under the vault lock.
    Written {
        vault: Arc<VaultCtx>,
        path: String,
        old: Option<Vec<u8>>,
        new_hash: String,
        actor: Actor,
        /// The sync target of a pulled file.
        sync: Option<String>,
    },
    Moved {
        vault: Arc<VaultCtx>,
        from: String,
        to: String,
        folder: bool,
    },
    Deleted {
        vault: Arc<VaultCtx>,
        path: String,
        folder: bool,
    },
    /// An author's session ended; `None`: every session of the vault.
    SessionEnd {
        vault: Arc<VaultCtx>,
        author: Option<Author>,
    },
    /// Each vault with the days it keeps (`None`: all).
    Prune(Vec<(Arc<VaultCtx>, Option<u32>)>),
    Flush(oneshot::Sender<()>),
}

/// The version store's sending side.
#[derive(Clone)]
pub(crate) struct History {
    tx: SyncSender<Op>,
}

/// The store as one vault's writes see it.
#[derive(Clone)]
pub(crate) struct Sink {
    history: History,
    vault: Arc<VaultCtx>,
}

impl Sink {
    pub(crate) fn new(history: History, vault: VaultCtx) -> Self {
        Self {
            history,
            vault: Arc::new(vault),
        }
    }

    /// `path` (vault-relative file) was `old` and now hashes to `new_hash`.
    pub(crate) fn written(
        &self,
        path: String,
        old: Option<&[u8]>,
        new: &[u8],
        actor: &Actor,
        sync: Option<&str>,
    ) {
        self.history.send(Op::Written {
            vault: self.vault.clone(),
            path,
            old: old.map(<[u8]>::to_vec),
            new_hash: hash(new),
            actor: actor.clone(),
            sync: sync.map(str::to_string),
        });
    }

    pub(crate) fn moved(&self, from: String, to: String, folder: bool) {
        self.history.send(Op::Moved {
            vault: self.vault.clone(),
            from,
            to,
            folder,
        });
    }

    pub(crate) fn deleted(&self, path: String, folder: bool) {
        self.history.send(Op::Deleted {
            vault: self.vault.clone(),
            path,
            folder,
        });
    }

    pub(crate) fn session_end(&self, author: Option<Author>) {
        self.history.send(Op::SessionEnd {
            vault: self.vault.clone(),
            author,
        });
    }

    pub(crate) fn vault(&self) -> Arc<VaultCtx> {
        self.vault.clone()
    }
}

impl History {
    /// Opens (creates, migrates) the store at `path` and starts its thread.
    pub(crate) fn open(path: &Path) -> Result<Self, String> {
        let conn = connect(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("version store: {e}"))?;
        let (tx, rx) = sync_channel(QUEUE);
        std::thread::Builder::new()
            .name("history".into())
            .spawn(move || Store { conn, runtime }.serve(rx))
            .map_err(|e| format!("version store: {e}"))?;
        Ok(Self { tx })
    }

    /// Never blocks: a save does not wait on the store.
    fn send(&self, op: Op) {
        if let Err(e) = self.tx.try_send(op) {
            eprintln!("history: an operation was dropped ({e})");
        }
    }

    pub(crate) fn prune(&self, vaults: Vec<(Arc<VaultCtx>, Option<u32>)>) {
        self.send(Op::Prune(vaults));
    }

    /// Waits until every operation sent so far is done (shutdown). The caller holds no vault
    /// lock.
    pub(crate) async fn flush(&self) {
        let (done, wait) = oneshot::channel();
        let tx = self.tx.clone();
        let sent = tokio::task::spawn_blocking(move || tx.send(Op::Flush(done)).is_ok()).await;
        if sent.unwrap_or(false) {
            let _ = wait.await;
        }
    }
}

fn connect(path: &Path) -> Result<Connection, String> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| e.to_string())?;
    }
    let text = |e: rusqlite::Error| e.to_string();
    let mut conn = Connection::open(path).map_err(text)?;
    conn.busy_timeout(Duration::from_secs(5)).map_err(text)?;
    // Before the first table: what lets a prune give pages back.
    conn.execute_batch("PRAGMA auto_vacuum = INCREMENTAL; PRAGMA journal_mode = WAL;")
        .map_err(text)?;
    let tx = conn.transaction().map_err(text)?;
    tx.execute(
        "CREATE TABLE IF NOT EXISTS schema_version (version INTEGER NOT NULL)",
        [],
    )
    .map_err(text)?;
    let current: i64 = tx
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_version",
            [],
            |row| row.get(0),
        )
        .map_err(text)?;
    for (step, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        tx.execute(sql, []).map_err(text)?;
        tx.execute(
            "INSERT INTO schema_version (version) VALUES (?1)",
            [step as i64 + 1],
        )
        .map_err(text)?;
    }
    tx.commit().map_err(text)?;
    Ok(conn)
}

fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// `note.written_by`, `pending.author`.
fn author_key(author: Author) -> String {
    match author {
        Author::Owner => "owner".into(),
        Author::Instance => "instance".into(),
        Author::User(id) => format!("user:{id}"),
    }
}

fn parse_author(key: &str) -> Author {
    match key {
        "owner" => Author::Owner,
        other => other
            .strip_prefix("user:")
            .and_then(|id| id.parse().ok())
            .map_or(Author::Instance, Author::User),
    }
}

/// A note's bytes for a version: a regular file inside the vault, never through a symlink.
fn read_note(root: &Path, rel: &str) -> Option<Vec<u8>> {
    let path = root.join(rel);
    let real = std::fs::canonicalize(path.parent()?).ok()?;
    if !real.starts_with(root) {
        return None;
    }
    if !std::fs::symlink_metadata(&path).ok()?.is_file() {
        return None;
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    let file = options.open(&path).ok()?;
    let mut bytes = Vec::new();
    file.take(MAX_VERSION_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= MAX_VERSION_BYTES).then_some(bytes)
}

struct Note {
    id: i64,
    path: String,
    written_hash: Option<String>,
    written_by: Option<String>,
    written_via: Option<String>,
}

/// Who a stored version names.
enum By<'a> {
    Actor(Author, &'a str),
    /// Outside FluffMind, or a sync target.
    Nobody(&'a str),
}

struct Store {
    conn: Connection,
    /// For the identity lookup (`git config`).
    runtime: tokio::runtime::Runtime,
}

impl Store {
    fn serve(self, rx: Receiver<Op>) {
        let mut later = VecDeque::new();
        loop {
            let op = match later.pop_front() {
                Some(op) => op,
                None => match rx.recv() {
                    Ok(op) => op,
                    Err(_) => return,
                },
            };
            let done = match op {
                Op::SessionEnd { vault, author } => {
                    self.session_end(&rx, &mut later, vault, author)
                }
                op => self.apply(op),
            };
            if let Err(e) = done {
                eprintln!("history: {e}");
            }
        }
    }

    fn apply(&self, op: Op) -> rusqlite::Result<()> {
        match op {
            Op::Written {
                vault,
                path,
                old,
                new_hash,
                actor,
                sync,
            } => self.written(&vault, &path, old, &new_hash, &actor, sync),
            Op::Moved {
                vault,
                from,
                to,
                folder,
            } => self.moved(&vault, &from, &to, folder),
            Op::Deleted {
                vault,
                path,
                folder,
            } => self.deleted(&vault, &path, folder),
            Op::Prune(vaults) => self.prune(&vaults),
            Op::Flush(done) => {
                let _ = done.send(());
                Ok(())
            }
            Op::SessionEnd { .. } => Ok(()),
        }
    }

    fn vault_row(&self, vault: &VaultCtx) -> rusqlite::Result<i64> {
        let root = vault.root.to_string_lossy();
        self.conn.execute(
            "INSERT OR IGNORE INTO vault (vault_id, root) VALUES (?1, ?2)",
            params![vault.id, root],
        )?;
        self.conn.query_row(
            "SELECT id FROM vault WHERE vault_id = ?1 AND root = ?2",
            params![vault.id, root],
            |row| row.get(0),
        )
    }

    /// The live note at `path`, made at first sight.
    fn note(&self, vault: &VaultCtx, path: &str) -> rusqlite::Result<Note> {
        let row = self.vault_row(vault)?;
        let key = fold_path(vault.folds_case, path);
        let read = || {
            self.conn
                .query_row(
                    "SELECT id, path, written_hash, written_by, written_via FROM note WHERE vault = ?1 AND key = ?2 AND deleted = 0",
                    params![row, key],
                    |r| {
                        Ok(Note {
                            id: r.get(0)?,
                            path: r.get(1)?,
                            written_hash: r.get(2)?,
                            written_by: r.get(3)?,
                            written_via: r.get(4)?,
                        })
                    },
                )
                .optional()
        };
        if let Some(note) = read()? {
            return Ok(note);
        }
        self.conn.execute(
            "INSERT INTO note (vault, path, key) VALUES (?1, ?2, ?3)",
            params![row, path, key],
        )?;
        Ok(Note {
            id: self.conn.last_insert_rowid(),
            path: path.to_string(),
            written_hash: None,
            written_by: None,
            written_via: None,
        })
    }

    fn last_version(&self, note: i64) -> rusqlite::Result<Option<String>> {
        self.conn
            .query_row(
                "SELECT hash FROM version WHERE note = ?1 ORDER BY id DESC LIMIT 1",
                [note],
                |row| row.get(0),
            )
            .optional()
    }

    fn store_version(
        &self,
        vault: &VaultCtx,
        note: i64,
        bytes: &[u8],
        by: By,
    ) -> rusqlite::Result<()> {
        let (user, name, via) = match by {
            By::Nobody(via) => (None, None, via),
            By::Actor(author, via) => {
                let name = self
                    .runtime
                    .block_on(vault.identities.identity_of(author))
                    .0;
                let user = match author {
                    Author::User(id) => Some(id),
                    _ => None,
                };
                (user, Some(name), via)
            }
        };
        let hash = hash(bytes);
        let size = bytes.len() as i64;
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "INSERT OR IGNORE INTO blob (hash, size, data) VALUES (?1, ?2, ?3)",
            params![hash, size, bytes],
        )?;
        tx.execute(
            "INSERT INTO version (note, at, author_user, author_name, via, hash, size) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![note, now(), user, name, via, hash, size],
        )?;
        tx.commit()
    }

    /// ADR-036 § 4: what the replaced bytes are, then whose write this is.
    fn written(
        &self,
        vault: &VaultCtx,
        path: &str,
        old: Option<Vec<u8>>,
        new_hash: &str,
        actor: &Actor,
        sync: Option<String>,
    ) -> rusqlite::Result<()> {
        let old_hash = old.as_deref().map(hash);
        // Nothing changed: nobody's text to keep, nobody's session.
        if old_hash.as_deref() == Some(new_hash) {
            return Ok(());
        }
        let note = self.note(vault, path)?;
        let author = author_key(actor.author);
        let via = match (&sync, &actor.via) {
            (Some(target), _) => format!("sync {target}"),
            (None, Some(via)) => via.to_string(),
            (None, None) => "web".into(),
        };
        if let (Some(old), Some(old_hash)) = (&old, &old_hash) {
            let seen = self.last_version(note.id)?.as_ref() == Some(old_hash);
            let written = note.written_hash.as_ref() == Some(old_hash);
            let same = note.written_by.as_ref() == Some(&author)
                && note.written_via.as_ref() == Some(&via);
            if !seen && !(written && same) && old.len() as u64 <= MAX_VERSION_BYTES {
                match (&note.written_by, &note.written_via) {
                    (Some(by), Some(their_via)) if written => {
                        let by_sync = their_via.starts_with("sync ");
                        let by_who = match by_sync {
                            true => By::Nobody(their_via),
                            false => By::Actor(parse_author(by), their_via),
                        };
                        self.store_version(vault, note.id, old, by_who)?;
                        if *by != author {
                            self.conn.execute(
                                "DELETE FROM pending WHERE author = ?1 AND note = ?2",
                                params![by, note.id],
                            )?;
                        }
                    }
                    _ => {
                        let outside = sync.as_ref().map(|_| via.as_str()).unwrap_or("outside");
                        self.store_version(vault, note.id, old, By::Nobody(outside))?;
                    }
                }
            }
        }
        self.conn.execute(
            "UPDATE note SET written_hash = ?2, written_by = ?3, written_via = ?4 WHERE id = ?1",
            params![note.id, new_hash, author, via],
        )?;
        self.conn.execute(
            "INSERT OR IGNORE INTO pending (author, note) VALUES (?1, ?2)",
            params![author, note.id],
        )?;
        Ok(())
    }

    /// The live notes at `path`, or under it for a folder: `(id, path)`.
    fn under(
        &self,
        vault: &VaultCtx,
        path: &str,
        folder: bool,
    ) -> rusqlite::Result<Vec<(i64, String)>> {
        let row = self.vault_row(vault)?;
        let key = fold_path(vault.folds_case, path);
        let prefix = format!("{key}/");
        let mut statement = self.conn.prepare(
            "SELECT id, path FROM note WHERE vault = ?1 AND deleted = 0 AND (key = ?2 OR (?3 AND substr(key, 1, length(?4)) = ?4))",
        )?;
        let notes = statement
            .query_map(params![row, key, folder, prefix], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?
            .collect();
        notes
    }

    fn moved(&self, vault: &VaultCtx, from: &str, to: &str, folder: bool) -> rusqlite::Result<()> {
        let moving = self.under(vault, from, folder)?;
        // Segments, not bytes: folding may change a name's length.
        let depth = from.split('/').count();
        // A move never overwrites: a row still live at the target is of a file that went
        // away outside the app.
        for (id, _) in self.under(vault, to, folder)? {
            if !moving.iter().any(|(m, _)| *m == id) {
                self.conn
                    .execute("UPDATE note SET deleted = 1 WHERE id = ?1", [id])?;
                self.conn
                    .execute("DELETE FROM pending WHERE note = ?1", [id])?;
            }
        }
        for (id, path) in moving {
            let rest: Vec<&str> = path.split('/').skip(depth).collect();
            let landed = match rest.is_empty() {
                true => to.to_string(),
                false => format!("{to}/{}", rest.join("/")),
            };
            self.conn.execute(
                "UPDATE note SET path = ?2, key = ?3 WHERE id = ?1",
                params![id, landed, fold_path(vault.folds_case, &landed)],
            )?;
        }
        Ok(())
    }

    /// The rows stay, with their versions; a note made at that path later is a new one.
    fn deleted(&self, vault: &VaultCtx, path: &str, folder: bool) -> rusqlite::Result<()> {
        for (id, _) in self.under(vault, path, folder)? {
            self.conn
                .execute("UPDATE note SET deleted = 1 WHERE id = ?1", [id])?;
            self.conn
                .execute("DELETE FROM pending WHERE note = ?1", [id])?;
        }
        Ok(())
    }

    /// Applies the operations already sent that change what a version needs; the others wait.
    fn apply_queued(&self, queued: Vec<Op>, later: &mut VecDeque<Op>) {
        for op in queued {
            match op {
                op @ (Op::Written { .. } | Op::Moved { .. } | Op::Deleted { .. }) => {
                    if let Err(e) = self.apply(op) {
                        eprintln!("history: {e}");
                    }
                }
                op => later.push_back(op),
            }
        }
    }

    /// The live note `id` if it is still at `path`.
    fn note_row(&self, id: i64, path: &str) -> rusqlite::Result<Option<Note>> {
        let mut found = self.conn.prepare(
            "SELECT id, path, written_hash, written_by, written_via FROM note WHERE id = ?1 AND path = ?2 AND deleted = 0",
        )?;
        let mut rows = found.query_map(params![id, path], |r| {
            Ok(Note {
                id: r.get(0)?,
                path: r.get(1)?,
                written_hash: r.get(2)?,
                written_by: r.get(3)?,
                written_via: r.get(4)?,
            })
        })?;
        rows.next().transpose()
    }

    /// ADR-036 § 3 and § 5. The vault lock is held only to take what was sent so far and to
    /// read the files (a write whose operation is still queued never reads as `outside`);
    /// every store call runs outside it, so a save never waits on the store.
    fn session_end(
        &self,
        rx: &Receiver<Op>,
        later: &mut VecDeque<Op>,
        vault: Arc<VaultCtx>,
        author: Option<Author>,
    ) -> rusqlite::Result<()> {
        let queued: Vec<Op> = later.drain(..).chain(rx.try_iter()).collect();
        self.apply_queued(queued, later);
        let row = self.vault_row(&vault)?;
        let only = author.map(author_key);
        let due: Vec<(String, Note)> = self
            .conn
            .prepare(
                "SELECT p.author, n.id, n.path, n.written_hash, n.written_by, n.written_via FROM pending p JOIN note n ON n.id = p.note WHERE n.vault = ?1 AND n.deleted = 0 AND (?2 IS NULL OR p.author = ?2)",
            )?
            .query_map(params![row, only], |r| {
                Ok((
                    r.get(0)?,
                    Note {
                        id: r.get(1)?,
                        path: r.get(2)?,
                        written_hash: r.get(3)?,
                        written_by: r.get(4)?,
                        written_via: r.get(5)?,
                    },
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        // Under the lock: channel and file reads only. Writers send their operation while
        // holding it, so every write the files show is in `after`.
        let held = vault.lock.blocking_lock();
        let after: Vec<Op> = rx.try_iter().collect();
        let read: Vec<(String, Note, Option<Vec<u8>>)> = due
            .into_iter()
            .map(|(author, note)| {
                let bytes = read_note(&vault.root, &note.path);
                (author, note, bytes)
            })
            .collect();
        drop(held);
        self.apply_queued(after, later);
        for (author, note, bytes) in read {
            // The row as the late operations left it; a note moved or deleted meanwhile
            // keeps its pending row for the next end.
            let Some(note) = self.note_row(note.id, &note.path)? else {
                continue;
            };
            let theirs = note.written_by.as_ref() == Some(&author);
            if let Some(bytes) = bytes.filter(|_| theirs) {
                let now = hash(&bytes);
                if self.last_version(note.id)?.as_ref() != Some(&now) {
                    let via = note.written_via.as_deref().unwrap_or("web");
                    let by = if note.written_hash.as_ref() != Some(&now) {
                        By::Nobody("outside")
                    } else if via.starts_with("sync ") {
                        By::Nobody(via)
                    } else {
                        By::Actor(parse_author(&author), via)
                    };
                    self.store_version(&vault, note.id, &bytes, by)?;
                }
            }
            self.conn.execute(
                "DELETE FROM pending WHERE author = ?1 AND note = ?2",
                params![author, note.id],
            )?;
        }
        Ok(())
    }

    /// ADR-036 § 8: old trash entries, then old versions (never a live note's latest, never
    /// one of a note the trash still holds), then unnamed blobs.
    fn prune(&self, vaults: &[(Arc<VaultCtx>, Option<u32>)]) -> rusqlite::Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for (vault, days) in vaults {
            let Some(days) = days else { continue };
            let row = self.vault_row(vault)?;
            let cutoff = now() - i64::from(*days) * DAY;
            tx.execute(
                "DELETE FROM trash_file WHERE trash IN (SELECT id FROM trash WHERE vault = ?1 AND at < ?2)",
                params![row, cutoff],
            )?;
            tx.execute(
                "DELETE FROM trash WHERE vault = ?1 AND at < ?2",
                params![row, cutoff],
            )?;
            tx.execute(
                "DELETE FROM version WHERE at < ?2
                   AND note IN (SELECT id FROM note WHERE vault = ?1)
                   AND note NOT IN (SELECT note FROM trash_file WHERE note IS NOT NULL)
                   AND NOT (id = (SELECT MAX(v.id) FROM version v WHERE v.note = version.note)
                            AND note IN (SELECT id FROM note WHERE deleted = 0))",
                params![row, cutoff],
            )?;
        }
        tx.execute(
            "DELETE FROM blob WHERE hash NOT IN (SELECT hash FROM version) AND hash NOT IN (SELECT hash FROM trash_file)",
            [],
        )?;
        tx.commit()?;
        // One row per freed page: all of them must be stepped through.
        let mut vacuum = self.conn.prepare("PRAGMA incremental_vacuum")?;
        let mut rows = vacuum.query([])?;
        while rows.next()?.is_some() {}
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(root: &Path) -> VaultCtx {
        VaultCtx {
            id: "v".into(),
            root: root.to_path_buf(),
            folds_case: false,
            lock: Arc::default(),
            identities: Identities::none(root.to_path_buf()),
        }
    }

    fn count(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    /// Alice writes, Bob writes over it in her session: each keeps their own text.
    #[test]
    fn two_authors_on_one_note_each_keep_their_text() {
        use crate::snapshot::Via;
        let dir = tempfile::tempdir().unwrap();
        let store = Store {
            conn: connect(&dir.path().join("history.db")).unwrap(),
            runtime: tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap(),
        };
        let vault = Arc::new(ctx(dir.path()));
        let actor = |user, via| Actor {
            author: Author::User(user),
            via: Some(via),
        };
        let (alice, bob) = (
            actor(1, Via::Web),
            actor(2, Via::Agent("helper".to_string())),
        );
        let new_hash = |text: &str| hash(text.as_bytes());
        for (old, new, who) in [(None, "alice", &alice), (Some("alice"), "bob", &bob)] {
            let old = old.map(|t: &str| t.as_bytes().to_vec());
            store
                .written(&vault, "n.md", old, &new_hash(new), who, None)
                .unwrap();
        }
        std::fs::write(dir.path().join("n.md"), "bob").unwrap();
        let (_tx, rx) = sync_channel(1);
        for author in [alice.author, bob.author] {
            store
                .session_end(&rx, &mut VecDeque::new(), vault.clone(), Some(author))
                .unwrap();
        }
        let rows: Vec<(i64, String, String)> = store
            .conn
            .prepare("SELECT author_user, via, hash FROM version ORDER BY id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(
            rows,
            [
                (1, "web".to_string(), new_hash("alice")),
                (2, "agent helper".to_string(), new_hash("bob")),
            ]
        );
    }

    /// ADR-036 § 5: a session end never holds the vault lock while the store is busy.
    #[test]
    fn a_session_end_does_not_hold_the_vault_lock_while_the_store_is_busy() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("history.db");
        let store = Store {
            conn: connect(&db).unwrap(),
            runtime: tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap(),
        };
        let vault = Arc::new(ctx(dir.path()));
        // Another connection holds the write lock: the store's next write waits on it.
        let blocker = Connection::open(&db).unwrap();
        blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
        let mut later = VecDeque::new();
        later.push_back(Op::Written {
            vault: vault.clone(),
            path: "n.md".into(),
            old: None,
            new_hash: hash(b"x"),
            actor: Actor {
                author: Author::Owner,
                via: None,
            },
            sync: None,
        });
        let busy = vault.clone();
        let worker = std::thread::spawn(move || {
            let (_tx, rx) = sync_channel(1);
            let _ = store.session_end(&rx, &mut later, busy, None);
        });
        std::thread::sleep(Duration::from_millis(300));
        assert!(!worker.is_finished(), "the store should still be waiting");
        assert!(vault.lock.try_lock().is_ok(), "a save would have waited");
        blocker.execute_batch("ROLLBACK").unwrap();
        worker.join().unwrap();
    }

    #[test]
    fn a_prune_keeps_latest_and_trashed_versions() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store {
            conn: connect(&dir.path().join("history.db")).unwrap(),
            runtime: tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap(),
        };
        let vault = Arc::new(ctx(dir.path()));
        for path in ["live.md", "trashed.md"] {
            let note = store.note(&vault, path).unwrap();
            for text in ["one", "two"] {
                let bytes = format!("{path} {text}");
                store
                    .store_version(&vault, note.id, bytes.as_bytes(), By::Nobody("outside"))
                    .unwrap();
            }
        }
        store
            .conn
            .execute_batch(
                "UPDATE version SET at = 0;
                 INSERT INTO trash (vault, kind, path, at, files, size) VALUES (1, 'note', 'trashed.md', 9999999999, 1, 1);
                 INSERT INTO trash_file (trash, path, hash, note) VALUES (1, 'trashed.md', 'x', 2);
                 UPDATE note SET deleted = 1 WHERE id = 2;",
            )
            .unwrap();
        store.prune(&[(vault.clone(), None)]).unwrap();
        assert_eq!(count(&store.conn, "SELECT COUNT(*) FROM version"), 4);
        store.prune(&[(vault.clone(), Some(30))]).unwrap();
        // The live note's latest, and both of the trashed one.
        assert_eq!(count(&store.conn, "SELECT COUNT(*) FROM version"), 3);
        assert_eq!(count(&store.conn, "SELECT COUNT(*) FROM blob"), 3);
    }
}
