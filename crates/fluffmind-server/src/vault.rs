//! Note and folder files under one vault root (PLAN-043 R1). No Git on any path here:
//! snapshots are a separate, opt-in module (R3).
//!
//! Every mutation holds the vault's mutex, so two writes to one vault never interleave
//! (the Node server keeps its own workspace lock in front of this one).

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use tokio::sync::{Mutex, OwnedMutexGuard};
use unicode_normalization::UnicodeNormalization;

use crate::attachments::is_attachment;
use crate::fsio::write_atomic;
use crate::index::{
    in_content_roots, read_lossy, real_parent, Graph, GraphNode, Index, NoteRead, NoteSummary,
    SearchHit,
};
use crate::parser::{parse_note, patch_note_file, serialize_note_file};

/// Marks an explicit (possibly empty) folder; same name as the Node server's.
pub const FOLDER_MARKER: &str = ".fluffmind-folder";
/// Where a Foam vault keeps its daily-note template.
const DAILY_TEMPLATE: &str = ".foam/templates/daily-note.md";
/// A folder holding more entries than this is not moved by the app (ADR-028 § 6).
pub const MOVE_CAP: usize = 5_000;

#[derive(Debug)]
pub enum VaultError {
    Invalid(String),
    NotFound(String),
    Conflict(String),
    /// HTTP status, a `reason` the SPA names (ADR-028 § 6), the message.
    Refused(u16, &'static str, String),
    Io(std::io::Error),
}

impl From<std::io::Error> for VaultError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

fn invalid(message: &str) -> VaultError {
    VaultError::Invalid(message.to_string())
}

fn refused(status: u16, reason: &'static str, message: &str) -> VaultError {
    VaultError::Refused(status, reason, message.to_string())
}

fn taken() -> VaultError {
    refused(
        409,
        "exists",
        "A note or folder with that name is already there",
    )
}

fn symlinked() -> VaultError {
    refused(
        409,
        "symlink",
        "A symlink or a symlinked folder is never moved",
    )
}

pub struct Vault {
    /// Canonical root: symlink checks compare canonical paths against it.
    root: PathBuf,
    /// Shared with the vault's snapshot, so a commit never interleaves with a write.
    lock: Arc<Mutex<()>>,
    index: Arc<Index>,
    /// ADR-012: no note or folder is written outside them; empty = the whole vault.
    content_roots: Vec<String>,
    /// The file system takes `Note` and `note` for one name (APFS, NTFS): move checks compare
    /// case-folded paths (ADR-028 § 6).
    folds_case: bool,
    /// `MOVE_CAP`, lowered in tests.
    move_cap: usize,
    /// Set once this vault's file system refused a no-replace rename (warned once).
    racy: Arc<AtomicBool>,
}

/// sha256 hex of a file's bytes: the `contentHash` of the save API.
pub fn content_hash(raw: &str) -> String {
    format!("{:x}", Sha256::digest(raw.as_bytes()))
}

/// The UI's note save (`POST|PUT /api/notes`), as Node's `writeToWorkspace`.
pub struct Save<'a> {
    /// Markdown body, without frontmatter.
    pub body: &'a str,
    /// `None` keeps the frontmatter already in the file.
    pub frontmatter: Option<&'a Map<String, Value>>,
    /// sha256 of the file the client last saw: a different file on disk is a conflict.
    pub expected_hash: Option<&'a str>,
    /// Refuse an existing note (`POST`).
    pub create_only: bool,
}

/// Vault-relative POSIX path → absolute path, rejecting anything that could leave the
/// root lexically (`..`, absolute, backslashes, drive prefixes).
fn join_relative(root: &Path, rel: &str, what: &str) -> Result<PathBuf, VaultError> {
    let trimmed = rel.trim();
    if trimmed.is_empty() {
        return Err(VaultError::Invalid(format!("{what} is required")));
    }
    if trimmed.contains('\\') || trimmed.contains('\0') {
        return Err(VaultError::Invalid(format!(
            "{what} must use forward slashes only"
        )));
    }
    if trimmed.starts_with('/') || trimmed.ends_with('/') {
        return Err(VaultError::Invalid(format!(
            "{what} must not start or end with a slash"
        )));
    }
    let mut path = root.to_path_buf();
    for segment in trimmed.split('/') {
        if segment.is_empty() {
            return Err(VaultError::Invalid(format!(
                "{what} must not contain empty path segments"
            )));
        }
        if segment == "." || segment == ".." {
            return Err(VaultError::Invalid(format!(
                "{what} must not contain \".\" or \"..\" segments"
            )));
        }
        path.push(segment);
    }
    // A Windows drive prefix segment (`C:`) replaces the whole path on `push`.
    if !path.starts_with(root) {
        return Err(invalid("Path escapes the vault root"));
    }
    Ok(path)
}

/// A regular file opened without following a symlink, its folders resolving to themselves;
/// `None` for anything else (a symlink, a folder, a FIFO, gone, unreadable).
fn open_no_follow(path: &Path) -> Option<(std::fs::File, std::fs::Metadata)> {
    if !real_parent(path) {
        return None;
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    // `O_NONBLOCK`: a FIFO swapped in never blocks the open (no effect on a regular file).
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(
        &mut options,
        libc::O_NOFOLLOW | libc::O_NONBLOCK,
    );
    // FILE_FLAG_OPEN_REPARSE_POINT: open a symlink or junction itself, refused below.
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::custom_flags(&mut options, 0x0020_0000);
    let file = options.open(path).ok()?;
    let meta = file.metadata().ok()?;
    // FILE_ATTRIBUTE_REPARSE_POINT.
    #[cfg(windows)]
    {
        if std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0 {
            return None;
        }
    }
    meta.is_file().then_some((file, meta))
}

fn not_a_folder() -> VaultError {
    VaultError::Conflict("The attachments folder is a symlink or not a folder".into())
}

/// `path` (under the canonical root) is its own canonical path: no symlink anywhere on it.
// shortcut: check-then-act like `contained`, a folder swapped for a symlink right after the
// check is not caught; an `openat` walk would close it if the vault had untrusted writers.
async fn resolves_to_itself(path: &Path) -> bool {
    tokio::fs::canonicalize(path)
        .await
        .is_ok_and(|real| real == path)
}

/// `place_attachment`'s file work: `name`, else `stem-1.ext` … `stem-999.ext`, reserved with
/// `create_new`, then `temp` renamed onto it (the reserved name removed if that fails).
fn place_blocking(temp: &Path, folder: &Path, name: &str) -> Result<PathBuf, VaultError> {
    if std::fs::canonicalize(folder).ok().as_deref() != Some(folder) {
        return Err(not_a_folder());
    }
    let (stem, ext) = name.rsplit_once('.').unwrap_or((name, ""));
    for n in 0..1000 {
        let target = match n {
            0 => folder.join(name),
            n => folder.join(format!("{stem}-{n}.{ext}")),
        };
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
        if let Err(e) = std::fs::rename(temp, &target) {
            let _ = std::fs::remove_file(&target);
            return Err(e.into());
        }
        return Ok(target);
    }
    Err(VaultError::Conflict(format!(
        "\"{name}\" and its 999 numbered variants are taken"
    )))
}

async fn exists(path: &Path) -> Result<bool, VaultError> {
    // symlink_metadata: a dangling symlink still occupies the name.
    match tokio::fs::symlink_metadata(path).await {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

/// Whether `root`'s file system folds case: a probe file created under a lower-case name is
/// found under the upper-case one. `false` when the probe cannot be written.
fn probe_folds_case(root: &Path) -> bool {
    let lower = crate::fsio::temp_path(root);
    let name = lower.file_name().unwrap_or_default().to_string_lossy();
    let upper = root.join(name.to_uppercase());
    if std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lower)
        .is_err()
    {
        return false;
    }
    let folds = std::fs::symlink_metadata(&upper).is_ok();
    let _ = std::fs::remove_file(&lower);
    folds
}

/// A hidden segment (`.git`, `.foam`, `.obsidian`): never moved from or into (ADR-028 § 6).
fn hidden(rel: &str) -> Result<(), VaultError> {
    if rel
        .trim()
        .split('/')
        .any(|segment| segment.starts_with('.'))
    {
        return Err(refused(
            400,
            "hidden",
            "A hidden file or folder (a name starting with \".\") is never moved",
        ));
    }
    Ok(())
}

/// Entries under `dir`, symlinks not followed, counted up to `cap + 1`.
fn count_entries(dir: &Path, cap: usize) -> std::io::Result<usize> {
    let (mut count, mut stack) = (0, vec![dir.to_path_buf()]);
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            count += 1;
            if count > cap {
                return Ok(count);
            }
            if entry.file_type()?.is_dir() {
                stack.push(entry.path());
            }
        }
    }
    Ok(count)
}

/// Files a file manager leaves in the folders it opens (Finder, Explorer): a recursive delete
/// takes them with the folder, as an AppleDouble `._<name>` (`apple_double`) next to a `<name>`
/// the app shows.
/// Owner decision pending (card M1a review): the recommendation, in one place.
const OS_JUNK: [&str; 3] = [".DS_Store", "Thumbs.db", "desktop.ini"];

/// An AppleDouble file (macOS metadata on a foreign file system): its magic number, so a user's
/// own `._notes.md` is never taken for one.
fn apple_double(path: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 4];
    std::fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut head))
        .is_ok()
        && head == [0x00, 0x05, 0x16, 0x07]
}

/// Whether `dir` holds an entry the app does not show (ADR-028 § 6): a symlink, a dot entry
/// but the folder marker and `OS_JUNK`, a file neither note nor attachment.
fn holds_unknown(dir: &Path) -> std::io::Result<bool> {
    let shown = |name: &str, kind: &std::fs::FileType| {
        !name.starts_with('.')
            && (kind.is_dir() || kind.is_file() && (name.ends_with(".md") || is_attachment(name)))
    };
    let mut stack = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let mut entries = Vec::new();
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                return Ok(true);
            };
            entries.push((name, entry.file_type()?));
        }
        let known: std::collections::HashSet<&str> = entries
            .iter()
            .filter(|(name, kind)| shown(name, kind))
            .map(|(name, _)| name.as_str())
            .collect();
        for (name, kind) in &entries {
            if known.contains(name.as_str()) {
                if kind.is_dir() {
                    stack.push(dir.join(name));
                }
                continue;
            }
            let junk = kind.is_file()
                && (name == FOLDER_MARKER
                    || OS_JUNK.contains(&name.as_str())
                    || name.strip_prefix("._").is_some_and(|of| known.contains(of))
                        && apple_double(&dir.join(name)));
            if !junk {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// A rename through a temp name in progress: `<root>/.fluffmind-rename-<pid>.tmp` (never indexed,
/// never committed) names where the item waits and where it goes, until both steps are done.
const RENAME_JOURNAL: &str = ".fluffmind-rename-";

#[derive(Serialize, Deserialize)]
struct RenameJournal {
    /// Vault-relative, `/`-separated.
    temp: String,
    to: String,
}

/// `path` relative to `root`, `/`-separated (ids are UTF-8: they come from JSON requests).
fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// `from` → `temp` → `to`, `journal` (holding `entry`) written and synced first and removed once
/// done or rolled back, so a crash in between is finished at the next open (`recover_renames`).
fn rename_via_temp(
    rename: &dyn Fn(&Path, &Path) -> std::io::Result<()>,
    (from, temp, to): (&Path, &Path, &Path),
    journal: &Path,
    entry: &str,
) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = std::fs::File::create(journal)?;
    file.write_all(entry.as_bytes())?;
    file.sync_all()?;
    if let Err(e) = rename(from, temp) {
        let _ = std::fs::remove_file(journal);
        return Err(e);
    }
    let Err(e) = rename(temp, to) else {
        let _ = std::fs::remove_file(journal);
        return Ok(());
    };
    match rename(temp, from) {
        Ok(()) => {
            let _ = std::fs::remove_file(journal);
        }
        Err(back) => eprintln!(
            "fluffmind: WARNING: {} is left at {} ({back}); the next start moves it to {}",
            from.display(),
            temp.display(),
            to.display()
        ),
    }
    Err(e)
}

/// Finishes the renames a crash cut between their two steps (`rename_via_temp`): an item still
/// under its temp name goes where its journal says when that name is free; otherwise it stays,
/// logged, and its journal is kept for the next start.
// shortcut: a second process on the same vault (`fluffmind mcp`) mid-rename at that instant would
// race this; neither replaces anything (`rename_noreplace`), the loser fails and logs.
fn recover_renames(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !(name.starts_with(RENAME_JOURNAL) && name.ends_with(".tmp")) {
            continue;
        }
        let journal = entry.path();
        let paths = std::fs::read_to_string(&journal)
            .ok()
            .and_then(|text| serde_json::from_str::<RenameJournal>(&text).ok())
            .and_then(|j| {
                let temp = join_relative(root, &j.temp, "Rename journal").ok()?;
                Some((temp, join_relative(root, &j.to, "Rename journal").ok()?))
            });
        let Some((temp, to)) = paths else {
            eprintln!(
                "fluffmind: WARNING: unreadable rename journal {}, left as is",
                journal.display()
            );
            continue;
        };
        // Gone: the rename finished, or never started.
        if std::fs::symlink_metadata(&temp).is_ok() {
            let warned = AtomicBool::new(false);
            if let Err(e) = crate::fsio::rename_noreplace(&temp, &to, &warned) {
                eprintln!(
                    "fluffmind: WARNING: {} waits hidden at {} ({e}): rename it by hand",
                    to.display(),
                    temp.display()
                );
                continue;
            }
            eprintln!(
                "fluffmind: {} put back from {} (a rename cut short)",
                to.display(),
                temp.display()
            );
        }
        let _ = std::fs::remove_file(&journal);
    }
}

impl Vault {
    /// Starts the vault's file watcher; the index itself is built on first use. `folds_case`
    /// overrides the file system probe (tests); `move_cap` is `MOVE_CAP` but in tests.
    pub fn open(
        path: &Path,
        content_roots: Vec<String>,
        folds_case: Option<bool>,
        move_cap: usize,
    ) -> Result<Self, String> {
        let root =
            std::fs::canonicalize(path).map_err(|e| format!("Vault {}: {e}", path.display()))?;
        if !root.is_dir() {
            return Err(format!("Vault {} is not a directory", path.display()));
        }
        // Both before the watcher starts, so it never sees their files.
        let folds_case = folds_case.unwrap_or_else(|| probe_folds_case(&root));
        recover_renames(&root);
        Ok(Self {
            index: Arc::new(Index::open(root.clone(), content_roots.clone())),
            folds_case,
            root,
            lock: Arc::default(),
            content_roots,
            move_cap,
            racy: Arc::default(),
        })
    }

    /// A path as the move checks compare it: where the file system folds case, case-folded
    /// and in one Unicode form (APFS takes NFC and NFD for one name).
    fn fold(&self, path: &str) -> String {
        match self.folds_case {
            true => path.nfc().collect::<String>().to_lowercase(),
            false => path.to_string(),
        }
    }

    /// One name for this file system (`fold`). Only names compare here, never files: two
    /// distinct files are told apart by `free_target`.
    fn same_path(&self, a: &Path, b: &Path) -> bool {
        self.fold(&a.to_string_lossy()) == self.fold(&b.to_string_lossy())
    }

    /// `path` (under the canonical root) is its own canonical path: no symlink anywhere on it.
    /// A canonical path comes back in the case found on disk (macOS): compared by `same_path`.
    async fn resolves(&self, path: &Path) -> bool {
        tokio::fs::canonicalize(path)
            .await
            .is_ok_and(|real| self.same_path(&real, path))
    }

    /// The deepest existing folder above `path` resolves to itself: no symlinked folder on the
    /// way.
    async fn real_ancestor(&self, path: &Path) -> Result<bool, VaultError> {
        let mut probe = path.parent();
        while let Some(dir) = probe {
            match tokio::fs::symlink_metadata(dir).await {
                Ok(_) => return Ok(self.resolves(dir).await),
                Err(e) if e.kind() == ErrorKind::NotFound => probe = dir.parent(),
                Err(e) => return Err(e.into()),
            }
        }
        Ok(false)
    }

    /// `Err(exists)` when `to` is taken (D4a). `Ok(true)` when it names `from` itself (a case or
    /// Unicode variant): the move then goes through a temp name.
    async fn free_target(&self, from: &Path, to: &Path) -> Result<bool, VaultError> {
        let same_name = self.same_path(from, to);
        // The file system's own answer first: whatever entry it finds under that name.
        match tokio::fs::symlink_metadata(to).await {
            Ok(target) => {
                let source = tokio::fs::symlink_metadata(from).await?;
                #[cfg(unix)]
                let same = {
                    use std::os::unix::fs::MetadataExt;
                    (source.dev(), source.ino()) == (target.dev(), target.ino())
                };
                // shortcut: no inode on Windows, a case variant of the source's path is taken for
                // the source itself; the file id (`GetFileInformationByHandle`) would settle it.
                #[cfg(not(unix))]
                let same = {
                    let _ = (source, target);
                    same_name
                };
                return if same { Ok(true) } else { Err(taken()) };
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        // Where case folds, also the folder's listing: the `folds_case` override on a
        // case-sensitive file system (tests) still sees the variants.
        if self.folds_case {
            if let (Some(dir), Some(name)) = (to.parent(), to.file_name()) {
                let name = self.fold(&name.to_string_lossy());
                match tokio::fs::read_dir(dir).await {
                    Ok(mut entries) => {
                        while let Some(entry) = entries.next_entry().await? {
                            if self.fold(&entry.file_name().to_string_lossy()) == name
                                && !self.same_path(&entry.path(), from)
                            {
                                return Err(taken());
                            }
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::NotFound => {}
                    Err(e) => return Err(e.into()),
                }
            }
        }
        Ok(same_name)
    }

    /// The checks every move runs under the lock (ADR-028 § 6): the source exists (`is_dir`
    /// says which kind) and is no symlink nor under one, the target's deepest existing folder
    /// is no symlink, and the target is free. Returns the source's canonical path (its case on
    /// disk) and whether the target names the source itself (`free_target`).
    async fn check_move(
        &self,
        from: &Path,
        to: &Path,
        is_dir: bool,
    ) -> Result<(PathBuf, bool), VaultError> {
        let what = if is_dir { "Folder" } else { "Note" };
        match tokio::fs::symlink_metadata(from).await {
            Ok(meta) if meta.is_symlink() => return Err(symlinked()),
            Ok(meta) if meta.is_dir() == is_dir => {}
            Ok(_) => return Err(VaultError::NotFound(format!("{what} not found"))),
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return Err(VaultError::NotFound(format!("{what} not found")))
            }
            Err(e) => return Err(e.into()),
        }
        let real = tokio::fs::canonicalize(from).await?;
        if !self.same_path(&real, from) || !self.real_ancestor(to).await? {
            return Err(symlinked());
        }
        let same = self.free_target(from, to).await?;
        Ok((real, same))
    }

    /// Renames without ever replacing an entry (`fsio::rename_noreplace`: one created meanwhile
    /// by another program is a 409 too), creating the target's folders. A target naming the
    /// source itself (`same`) goes through a temp name.
    async fn move_path(&self, from: &Path, to: &Path, same: bool) -> Result<(), VaultError> {
        if let Some(dir) = to.parent() {
            tokio::fs::create_dir_all(dir).await?;
        }
        let temp = crate::fsio::temp_path(from.parent().unwrap_or(&self.root));
        let journal = self
            .root
            .join(format!("{RENAME_JOURNAL}{}.tmp", std::process::id()));
        let entry = {
            let rel = |path: &Path| relative(&self.root, path);
            serde_json::to_string(&RenameJournal {
                temp: rel(&temp),
                to: rel(to),
            })
            .map_err(std::io::Error::other)?
        };
        let (from, to, warned) = (from.to_path_buf(), to.to_path_buf(), self.racy.clone());
        tokio::task::spawn_blocking(move || {
            let rename = |a: &Path, b: &Path| crate::fsio::rename_noreplace(a, b, &warned);
            if !same {
                return rename(&from, &to);
            }
            // A case or Unicode variant of the same name: one step where the file system takes
            // it (APFS does), else through the temp name.
            match rename(&from, &to) {
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                done => return done,
            }
            rename_via_temp(&rename, (&from, &temp, &to), &journal, &entry)
        })
        .await
        .map_err(std::io::Error::other)?
        .map_err(|e| match e.kind() {
            ErrorKind::AlreadyExists => taken(),
            _ => e.into(),
        })
    }

    pub fn write_lock(&self) -> Arc<Mutex<()>> {
        self.lock.clone()
    }

    /// Files changed outside the API (a GitHub update): the index rebuilds on next use.
    pub fn rescan(&self) {
        self.index.tree_changed();
    }

    /// Runs blocking index work (directory walk, parsing) off the async runtime.
    async fn with_index<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Index) -> std::io::Result<T> + Send + 'static,
    ) -> Result<T, VaultError> {
        let index = self.index.clone();
        tokio::task::spawn_blocking(move || work(&index))
            .await
            .map_err(std::io::Error::other)?
            .map_err(VaultError::Io)
    }

    /// Notes sorted by title, and explicit folders.
    pub async fn list_notes(&self) -> Result<(Vec<NoteSummary>, Vec<String>), VaultError> {
        self.with_index(Index::list).await
    }

    /// An indexed note with its body and resolved links.
    pub async fn read_note(&self, id: &str) -> Result<NoteRead, VaultError> {
        let path = self.note_path(id).await?;
        let id = id.trim().to_string();
        self.with_index(move |index| index.read(&id, &path))
            .await?
            .ok_or_else(|| VaultError::NotFound("Note not found".into()))
    }

    pub async fn graph(&self) -> Result<Graph, VaultError> {
        self.with_index(Index::graph).await
    }

    pub async fn search(&self, query: String, limit: i64) -> Result<Vec<GraphNode>, VaultError> {
        self.with_index(move |index| index.search(&query, limit))
            .await
    }

    pub async fn find(&self, query: String, limit: i64) -> Result<Vec<SearchHit>, VaultError> {
        self.with_index(move |index| index.find(&query, limit))
            .await
    }

    /// Every attachment `(path, size)` of the index, sorted by path.
    pub async fn attachments(&self) -> Result<Vec<(String, u64)>, VaultError> {
        self.with_index(Index::attachments).await
    }

    /// An indexed attachment, opened once for reading (ADR-026 § 5): an allowed type in the
    /// index (content roots, no dot segment, no symlinked folder), a parent folder that
    /// resolves to itself, and a final path opened without following a symlink and checked
    /// to be a regular file on that same handle. Anything else is "not found".
    pub async fn open_attachment(
        &self,
        rel: &str,
    ) -> Result<(std::fs::File, std::fs::Metadata), VaultError> {
        let path = join_relative(&self.root, rel, "Attachment path")?;
        let rel = rel.trim().to_string();
        let not_found = || VaultError::NotFound("Attachment not found".into());
        if !is_attachment(&rel) {
            return Err(not_found());
        }
        if !self
            .with_index(move |index| index.has_attachment(&rel))
            .await?
        {
            return Err(not_found());
        }
        tokio::task::spawn_blocking(move || open_no_follow(&path))
            .await
            .map_err(std::io::Error::other)?
            .ok_or_else(not_found)
    }

    /// The folder uploads go to (ADR-026 § 1): `attachments/` at the root, or inside the first
    /// content root (PRD-046 Q1), created on first use. `(absolute, vault-relative)`. Refused
    /// (409) when it, or a folder above it, is a symlink or not a folder.
    pub async fn attachment_folder(&self) -> Result<(PathBuf, String), VaultError> {
        let rel = match self.content_roots.first() {
            Some(root) => format!("{root}/attachments"),
            None => "attachments".to_string(),
        };
        if rel.split('/').any(|segment| segment.starts_with('.')) {
            return Err(invalid("The attachments folder must not be hidden"));
        }
        self.writable(&rel)?;
        let path = join_relative(&self.root, &rel, "Attachments folder")?;
        match tokio::fs::symlink_metadata(&path).await {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(not_a_folder()),
            Err(e) if e.kind() == ErrorKind::NotFound => {
                // Never created through a symlinked content root.
                self.contained(path.clone()).await?;
                if let Some(parent) = path.parent() {
                    tokio::fs::create_dir_all(parent).await?;
                }
                match tokio::fs::create_dir(&path).await {
                    Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e.into()),
                    _ => {}
                }
            }
            Err(e) => return Err(e.into()),
        }
        if !resolves_to_itself(&path).await {
            return Err(not_a_folder());
        }
        Ok((path, rel))
    }

    /// Moves an uploaded temp file into `folder` (`attachment_folder`) under `name`, or
    /// `name-1` … `name-999` when taken: never over an existing file, also on a
    /// case-insensitive file system (`create_new` reserves the name). Returns the final
    /// vault-relative path with the write lock `held` (`write_lock`), given back for the
    /// caller's last step under it.
    ///
    /// Reserve and rename run as one blocking task that owns the lock: a request dropped
    /// meanwhile (the client went away) never leaves an empty reserved name, and the lock is
    /// released only once the task ends.
    pub async fn place_attachment(
        &self,
        held: OwnedMutexGuard<()>,
        temp: &Path,
        (folder, folder_rel): (&Path, &str),
        name: &str,
    ) -> Result<(String, OwnedMutexGuard<()>), VaultError> {
        let (temp, folder, name) = (temp.to_path_buf(), folder.to_path_buf(), name.to_string());
        let index = self.index.clone();
        let (target, held) = tokio::task::spawn_blocking(move || {
            let target = place_blocking(&temp, &folder, &name)?;
            index.note_changed(&target);
            Ok::<_, VaultError>((target, held))
        })
        .await
        .map_err(std::io::Error::other)??;
        let saved = target.file_name().unwrap_or_default().to_string_lossy();
        Ok((format!("{folder_rel}/{saved}"), held))
    }

    /// Removes an indexed attachment (PRD-046 Q5, the `write` role): inside the content
    /// roots, its folder resolving to itself, a regular file (a symlink is never removed).
    pub async fn delete_attachment(&self, rel: &str) -> Result<(), VaultError> {
        let path = join_relative(&self.root, rel, "Attachment path")?;
        let rel = rel.trim().to_string();
        let not_found = || VaultError::NotFound("Attachment not found".into());
        if !is_attachment(&rel) {
            return Err(not_found());
        }
        self.writable(&rel)?;
        let _guard = self.lock.lock().await;
        if !self
            .with_index(move |index| index.has_attachment(&rel))
            .await?
        {
            return Err(not_found());
        }
        let regular = tokio::fs::symlink_metadata(&path)
            .await
            .is_ok_and(|meta| meta.is_file());
        let real = {
            let path = path.clone();
            tokio::task::spawn_blocking(move || real_parent(&path))
                .await
                .map_err(std::io::Error::other)?
        };
        if !regular || !real {
            return Err(not_found());
        }
        tokio::fs::remove_file(&path).await?;
        self.index.note_changed(&path);
        Ok(())
    }

    /// Foam's daily-note template, when the vault has one (PRD-044 decision 7): "Today's
    /// note" fills it in. The index skips `.foam`, so it is read here; a symlink out of the
    /// vault is refused like any other path.
    pub async fn daily_template(&self) -> Result<Option<String>, VaultError> {
        let path = self
            .contained(join_relative(&self.root, DAILY_TEMPLATE, "Template path")?)
            .await?;
        match tokio::task::spawn_blocking(move || read_lossy(&path))
            .await
            .map_err(std::io::Error::other)?
        {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// The deepest existing part of `path` must resolve inside the root: a symlinked
    /// folder or note pointing outside the vault is refused.
    // shortcut: check-then-act, a symlink swapped in after the check is not caught; fine
    // while only the Node server and the operator write the vault.
    async fn contained(&self, path: PathBuf) -> Result<PathBuf, VaultError> {
        let mut probe = path.as_path();
        loop {
            match tokio::fs::canonicalize(probe).await {
                Ok(real) if real.starts_with(&self.root) => return Ok(path),
                Ok(_) => return Err(invalid("Path escapes the vault root")),
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    probe = probe
                        .parent()
                        .ok_or_else(|| invalid("Path escapes the vault root"))?;
                }
                Err(e) => return Err(e.into()),
            }
        }
    }

    /// `assertWithinContentRoots` of the Node server, for every mutation (reads of a note
    /// outside the roots are already "not found": the index never sees it).
    fn writable(&self, rel: &str) -> Result<(), VaultError> {
        if in_content_roots(rel.trim(), &self.content_roots) {
            return Ok(());
        }
        Err(VaultError::Invalid(format!(
            "Path \"{}\" is outside configured content roots",
            rel.trim()
        )))
    }

    async fn note_path(&self, id: &str) -> Result<PathBuf, VaultError> {
        if id.trim().ends_with(".md") {
            return Err(invalid("Note id must not include the .md extension"));
        }
        let mut path = join_relative(&self.root, id, "Note id")?;
        path.as_mut_os_string().push(".md");
        self.contained(path).await
    }

    async fn folder_path(&self, folder: &str) -> Result<PathBuf, VaultError> {
        self.contained(join_relative(&self.root, folder, "Folder path")?)
            .await
    }

    /// Returns whether the note was created.
    pub async fn write_note(&self, id: &str, content: &str) -> Result<bool, VaultError> {
        self.writable(id)?;
        let _guard = self.lock.lock().await;
        let path = self.note_path(id).await?;
        let created = !exists(&path).await?;
        write_atomic(&path, content.as_bytes()).await?;
        self.index.note_changed(&path);
        Ok(created)
    }

    /// Body + frontmatter into one file, checked and written under the vault lock.
    /// Returns whether the note was created and the hash of the file written.
    pub async fn save_note(&self, id: &str, save: Save<'_>) -> Result<(bool, String), VaultError> {
        self.writable(id)?;
        let _guard = self.lock.lock().await;
        let path = self.note_path(id).await?;
        let existing = match tokio::fs::read_to_string(&path).await {
            Ok(raw) => Some(raw),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        // An editor still open on a moved or deleted note never recreates it (ADR-028 § 7).
        if existing.is_none() && save.expected_hash.is_some() && !save.create_only {
            return Err(refused(409, "gone", "The note was moved or deleted"));
        }
        if let Some(raw) = &existing {
            if save.create_only {
                return Err(VaultError::Conflict("Note already exists".into()));
            }
            if save
                .expected_hash
                .is_some_and(|h| !h.eq_ignore_ascii_case(&content_hash(raw)))
            {
                return Err(VaultError::Conflict("Content hash mismatch".into()));
            }
        }
        // The frontmatter block as written, but for the keys the save changes.
        let patched = match existing.as_deref() {
            Some(raw) => patch_note_file(raw, save.body, save.frontmatter),
            None => Err(None),
        };
        let raw = match patched {
            Ok(raw) => raw,
            Err(why) => {
                let kept = match (save.frontmatter, &existing) {
                    (None, Some(raw)) => match parse_note(raw).map(|note| note.frontmatter) {
                        Ok(Value::Object(map)) => map,
                        // A frontmatter the parser refuses is never dropped by a body-only save.
                        _ => {
                            return Err(invalid(
                                "The note's frontmatter cannot be kept: fix it first",
                            ))
                        }
                    },
                    _ => Map::new(),
                };
                if let Some(why) = why {
                    // Comments and the way values are written in that block are lost.
                    eprintln!(
                        "fluffmind: note \"{}\": frontmatter written anew ({why})",
                        id.trim()
                    );
                }
                serialize_note_file(save.body, save.frontmatter.unwrap_or(&kept))
            }
        };
        write_atomic(&path, raw.as_bytes()).await?;
        self.index.note_changed(&path);
        Ok((existing.is_none(), content_hash(&raw)))
    }

    /// Returns whether a file was removed (a missing note is not an error).
    pub async fn delete_note(&self, id: &str) -> Result<bool, VaultError> {
        self.writable(id)?;
        let _guard = self.lock.lock().await;
        let path = self.note_path(id).await?;
        let removed = match tokio::fs::remove_file(&path).await {
            Ok(()) => true,
            Err(e) if e.kind() == ErrorKind::NotFound => false,
            Err(e) => return Err(e.into()),
        };
        // Marked after the change: a list racing it must not consume the mark early.
        self.index.note_changed(&path);
        Ok(removed)
    }

    /// Returns the new id as the index names it (`indexed`).
    pub async fn rename_note(&self, id: &str, new_id: &str) -> Result<String, VaultError> {
        let (old, new) = (id.trim(), new_id.trim());
        if new.is_empty() || new == old {
            return Err(invalid("New note id is required"));
        }
        join_relative(&self.root, old, "Note id")?;
        join_relative(&self.root, new, "Note id")?;
        hidden(old)?;
        hidden(new)?;
        self.writable(old)?;
        self.writable(new)?;
        let _guard = self.lock.lock().await;
        let from = self.note_path(old).await?;
        let to = self.note_path(new).await?;
        let (real, same) = self.check_move(&from, &to, false).await?;
        self.move_path(&from, &to, same).await?;
        // The index knows the path in its case on disk.
        let (id, landed) = self.indexed(&to).await;
        self.index.note_changed(&real);
        self.index.note_changed(&landed);
        Ok(id.strip_suffix(".md").unwrap_or(&id).to_string())
    }

    /// Where `path` landed as the index names it: vault-relative, with each folder in its case
    /// on disk (a target typed `DOCS/b` lands in `Docs/b` where case folds), and its absolute path.
    async fn indexed(&self, path: &Path) -> (String, PathBuf) {
        let real = tokio::fs::canonicalize(path)
            .await
            .unwrap_or_else(|_| path.to_path_buf());
        (relative(&self.root, &real), real)
    }

    pub async fn create_folder(&self, folder: &str) -> Result<(), VaultError> {
        self.writable(folder)?;
        let _guard = self.lock.lock().await;
        let dir = self.folder_path(folder).await?;
        tokio::fs::create_dir_all(&dir).await?;
        tokio::fs::write(dir.join(FOLDER_MARKER), "{}\n").await?;
        self.index.tree_changed();
        Ok(())
    }

    /// Returns the new path as the index names it (`indexed`).
    pub async fn rename_folder(
        &self,
        folder: &str,
        new_folder: &str,
    ) -> Result<String, VaultError> {
        let (old, new) = (folder.trim(), new_folder.trim());
        if old == new {
            return Err(invalid("Folder path unchanged"));
        }
        join_relative(&self.root, old, "Folder path")?;
        join_relative(&self.root, new, "Folder path")?;
        hidden(old)?;
        hidden(new)?;
        if self.fold(new).starts_with(&format!("{}/", self.fold(old))) {
            return Err(refused(
                400,
                "into-itself",
                "A folder cannot move into itself",
            ));
        }
        self.writable(old)?;
        self.writable(new)?;
        let _guard = self.lock.lock().await;
        let from = self.folder_path(old).await?;
        let to = self.folder_path(new).await?;
        let (_, same) = self.check_move(&from, &to, true).await?;
        let (source, cap) = (from.clone(), self.move_cap);
        if tokio::task::spawn_blocking(move || count_entries(&source, cap))
            .await
            .map_err(std::io::Error::other)??
            > cap
        {
            return Err(refused(
                413,
                "too-large",
                &format!("A folder holding more than {cap} entries is moved with a file manager or git mv"),
            ));
        }
        self.move_path(&from, &to, same).await?;
        self.index.tree_changed();
        Ok(self.indexed(&to).await.0)
    }

    /// Without `recursive`, only a folder holding nothing but its marker is removed.
    pub async fn delete_folder(&self, folder: &str, recursive: bool) -> Result<(), VaultError> {
        self.writable(folder)?;
        let _guard = self.lock.lock().await;
        let dir = self.folder_path(folder).await?;
        if !exists(&dir).await? {
            return Err(VaultError::NotFound("Folder not found".into()));
        }
        if recursive {
            // The confirm's "N notes and M files" is the whole truth (ADR-028 § 6): nothing the
            // app does not show goes with it, the folder itself a symlink included.
            let scan = dir.clone();
            let unknown = !self.resolves(&dir).await
                || tokio::task::spawn_blocking(move || holds_unknown(&scan))
                    .await
                    .map_err(std::io::Error::other)??;
            if unknown {
                return Err(refused(
                    409,
                    "unknown-files",
                    "This folder holds files FluffMind does not show: remove them outside the app first",
                ));
            }
            tokio::fs::remove_dir_all(&dir).await?;
            self.index.tree_changed();
            return Ok(());
        }
        let mut entries = tokio::fs::read_dir(&dir).await?;
        while let Some(entry) = entries.next_entry().await? {
            if entry.file_name() != FOLDER_MARKER {
                return Err(VaultError::Conflict("Folder is not empty".into()));
            }
        }
        match tokio::fs::remove_file(dir.join(FOLDER_MARKER)).await {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        tokio::fs::remove_dir(&dir).await?;
        self.index.tree_changed();
        Ok(())
    }
}
