//! Note and folder files under one vault root (PLAN-043 R1). No Git on any path here:
//! snapshots are a separate, opt-in module (R3).
//!
//! Every mutation holds the vault's mutex, so two writes to one vault never interleave
//! (the Node server keeps its own workspace lock in front of this one).

use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use tokio::sync::{Mutex, OwnedMutexGuard};
use unicode_normalization::UnicodeNormalization;

use crate::attachments::{is_attachment, sanitize_name};
use crate::fsio::write_atomic;
use crate::history::trash::{Capture, Entry, TRASH_CAP};
use crate::history::{History, Sink, VaultCtx};
use crate::index::{
    in_content_roots, read_lossy, real_parent, Graph, GraphNode, Index, NoteRead, NoteSummary,
    SearchHit, TaggedList, IGNORED_DIRS, MAX_NOTE_BYTES,
};
use crate::pages::{is_page, MAX_PAGE};
use crate::parser::{
    body_start, frontmatter_text, parse_note, patch_note_file, serialize_note_file,
    title_or_file_name,
};
use crate::relink::{Kind, Move, Plan, Relink};
use crate::snapshot::{Actor, Identities};

/// Marks an explicit (possibly empty) folder; same name as the Node server's.
pub const FOLDER_MARKER: &str = ".fluffmind-folder";
/// Where a Foam vault keeps its daily-note template.
const DAILY_TEMPLATE: &str = ".foam/templates/daily-note.md";
/// A folder holding more entries than this is not moved by the app (ADR-028 § 6).
pub const MOVE_CAP: usize = 5_000;
/// A move's link rewrite plans within this, under the relay's 30 s (ADR-028 § 5).
pub const MOVE_BUDGET: Duration = Duration::from_secs(15);
/// An interrupted move's rewrite (ADR-028 § 5), at the vault root: a `.fluffmind-*.tmp` name,
/// never indexed nor committed. An unreadable one is kept as `MOVE_JOURNAL_BROKEN`.
const MOVE_JOURNAL: &str = ".fluffmind-move.journal.tmp";
const MOVE_JOURNAL_BROKEN: &str = ".fluffmind-move.journal.broken.tmp";
/// Temp files older than this are removed when a vault opens: no live write is that old.
const TEMP_AGE: Duration = Duration::from_secs(3600);

/// How moves run (ADR-028 § 5–6); tests lower the limits.
#[derive(Clone, Debug)]
pub struct MoveOptions {
    /// Whether the file system folds case; probed per vault when `None`.
    pub folds_case: Option<bool>,
    /// `MOVE_CAP`.
    pub cap: usize,
    /// `MOVE_BUDGET`.
    pub budget: Duration,
    /// Tests: the swap fails before its file of that index (rollback).
    pub fail_swap_at: Option<usize>,
}

impl Default for MoveOptions {
    fn default() -> Self {
        Self {
            folds_case: None,
            cap: MOVE_CAP,
            budget: MOVE_BUDGET,
            fail_swap_at: None,
        }
    }
}

/// Tests: files another program writes between a move's rename and its swap.
#[cfg(test)]
static EDITS_BEFORE_SWAP: std::sync::Mutex<Vec<(PathBuf, &str)>> =
    std::sync::Mutex::new(Vec::new());

/// What a move rewrote (ADR-028 § 1): the notes written (ids after the move), the links
/// changed in them, and the notes holding a link it left as it was, each with why.
#[derive(Debug, Default)]
pub struct Relinked {
    pub notes: Vec<String>,
    pub links: usize,
    pub skipped: Vec<Skipped>,
}

/// A note left as it was: its id after the move, and why (`Plan::Skipped`).
pub type Skipped = (String, &'static str);

impl Relinked {
    /// The answer's `links`.
    pub fn answer(&self) -> Value {
        let skipped: Vec<Value> = self
            .skipped
            .iter()
            .map(|(id, reason)| json!({ "id": id, "reason": reason }))
            .collect();
        json!({ "notes": self.notes.len(), "links": self.links, "skipped": skipped })
    }
}

#[derive(Debug)]
pub enum VaultError {
    Invalid(String),
    NotFound(String),
    Conflict(String),
    /// HTTP status, a `reason` the SPA names (ADR-028 § 6), the message.
    Refused(u16, &'static str, String),
    /// An agent write named a `contentHash` the file no longer has: the current one (PRD-052 § 1).
    Stale(String),
    Io(std::io::Error),
}

impl From<std::io::Error> for VaultError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl VaultError {
    /// The error's text (a sync status lists it against its file).
    pub fn message(&self) -> String {
        match self {
            Self::Invalid(m) | Self::NotFound(m) | Self::Conflict(m) | Self::Refused(_, _, m) => {
                m.clone()
            }
            Self::Stale(_) => STALE.to_string(),
            Self::Io(e) => e.to_string(),
        }
    }
}

pub const STALE: &str = "The note changed since it was read: read it again";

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
    /// The cap, the plan budget and the test hook of moves.
    moves: MoveOptions,
    /// Set once this vault's file system refused a no-replace rename (warned once).
    racy: Arc<AtomicBool>,
    /// No other process writes this folder while it is open (ADR-034 § 5).
    _folder: Option<Arc<crate::writer::FolderLock>>,
    /// Where replaced texts and moves go (ADR-036 § 4); none without a data dir.
    history: Option<Sink>,
    /// The store should be there and is not: only permanent deletes (ADR-036 § 6).
    trash_required: bool,
    /// The most bytes one delete keeps.
    trash_cap: u64,
}

/// One file a restore has created, kept to undo it or to announce it.
struct Written {
    full: PathBuf,
    rel: String,
    note: Option<i64>,
    kind: String,
    bytes: Vec<u8>,
}

/// What a trash restore made (ADR-036 § 7): vault-relative paths.
pub(crate) struct Restored {
    pub(crate) path: String,
    pub(crate) renamed: bool,
    pub(crate) folder: bool,
    /// `(path, kind)` of each file written.
    pub(crate) files: Vec<(String, String)>,
}

/// `path`, then `name (restored).ext`, `name (restored 2).ext` …; a folder's name has no
/// extension.
fn restored_name(path: &str, n: usize, folder: bool) -> String {
    if n == 0 {
        return path.to_string();
    }
    let (dir, name) = match path.rsplit_once('/') {
        Some((dir, name)) => (format!("{dir}/"), name),
        None => (String::new(), path),
    };
    let (stem, ext) = match name.rfind('.') {
        Some(dot) if !folder && dot > 0 => name.split_at(dot),
        _ => (name, ""),
    };
    match n {
        1 => format!("{dir}{stem} (restored){ext}"),
        n => format!("{dir}{stem} (restored {n}){ext}"),
    }
}

/// The kind the trash gives a file.
fn trash_kind(rel: &str) -> &'static str {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    if name == FOLDER_MARKER {
        "marker"
    } else if name.ends_with(".md") {
        "note"
    } else if is_attachment(rel) {
        "attachment"
    } else {
        "file"
    }
}

/// The files a recursive delete of `dir` takes and the trash keeps: all but file-manager
/// leftovers (`holds_unknown` passed, so any other dot entry is one).
fn trash_files(root: &Path, dir: &Path) -> std::io::Result<Vec<(String, &'static str)>> {
    let (mut files, mut stack) = (Vec::new(), vec![dir.to_path_buf()]);
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let kind = entry.file_type()?;
            if kind.is_dir() {
                stack.push(entry.path());
            } else if kind.is_file()
                && (name == FOLDER_MARKER
                    || !name.starts_with('.') && !OS_JUNK.contains(&name.as_str()))
            {
                let rel = relative(root, &entry.path());
                let kind = trash_kind(&rel);
                files.push((rel, kind));
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Creates `dir` and its missing parents, adding what it made to `made`, outermost first.
async fn make_dirs(dir: &Path, made: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let mut missing = Vec::new();
    let mut probe = dir;
    while !tokio::fs::try_exists(probe).await? {
        missing.push(probe.to_path_buf());
        let Some(parent) = probe.parent() else { break };
        probe = parent;
    }
    for dir in missing.into_iter().rev() {
        match tokio::fs::create_dir(&dir).await {
            Ok(()) => made.push(dir),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// A new file, never over anything (a symlink included).
async fn create_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use tokio::io::AsyncWriteExt;
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .await?;
    let written = async {
        file.write_all(bytes).await?;
        file.sync_all().await
    }
    .await;
    if written.is_err() {
        let _ = tokio::fs::remove_file(path).await;
    }
    written
}

/// What a failed restore made, removed again.
async fn undo_restore(files: &[PathBuf], folders: &[PathBuf]) {
    for file in files {
        let _ = tokio::fs::remove_file(file).await;
    }
    for folder in folders.iter().rev() {
        let _ = tokio::fs::remove_dir(folder).await;
    }
}

/// A path as the move checks compare it: where the file system folds case, case-folded and in
/// one Unicode form (APFS takes NFC and NFD for one name).
pub(crate) fn fold_path(folds_case: bool, path: &str) -> String {
    match folds_case {
        true => path.nfc().collect::<String>().to_lowercase(),
        false => path.to_string(),
    }
}

/// `raw` with top-level frontmatter keys removed and set in place, through `patch_note_file`
/// alone (`Vault::patch_frontmatter`; the CLI's git fallback, card A7): a block it cannot patch
/// so is `400 frontmatter-style`.
pub(crate) fn patch_text(
    raw: &str,
    set: &Map<String, Value>,
    unset: &[String],
) -> Result<String, VaultError> {
    let style = |why: &str| {
        refused(
            400,
            "frontmatter-style",
            &format!(
                "The frontmatter cannot be patched in place ({why}): write the whole note instead"
            ),
        )
    };
    let mut target = match parse_note(raw).map(|note| note.frontmatter) {
        Ok(Value::Object(map)) => map,
        _ => return Err(style("it does not parse")),
    };
    for key in unset {
        target.shift_remove(key);
    }
    for (key, value) in set {
        target.insert(key.clone(), value.clone());
    }
    patch_note_file(raw, &raw[body_start(raw)..], Some(&target))
        .map_err(|why| style(why.unwrap_or("it has no frontmatter block to keep")))
}

/// sha256 hex of a file's bytes: the `contentHash` of the save API.
pub fn content_hash(raw: &str) -> String {
    format!("{:x}", Sha256::digest(raw.as_bytes()))
}

/// A page's `ETag` and `expectedContentHash`: sha256 hex of the bytes as stored.
pub(crate) fn page_hash(raw: &[u8]) -> String {
    format!("{:x}", Sha256::digest(raw))
}

fn page_too_large() -> VaultError {
    refused(413, "too-large", "The page is larger than 25 MB")
}

/// The `size` bytes of an opened page (a file growing meanwhile stays under the cap).
pub(crate) async fn read_page(file: std::fs::File, size: u64) -> Result<Vec<u8>, VaultError> {
    use tokio::io::AsyncReadExt;
    let mut raw = Vec::with_capacity(size as usize);
    tokio::fs::File::from_std(file)
        .take(size)
        .read_to_end(&mut raw)
        .await?;
    Ok(raw)
}

/// An agent write's precondition (PRD-052 § 1): the file must exist (`409 gone`) and still have
/// the hash `expected` (`Stale`, with the hash it has). Hashed as reads hash it (`read_lossy`), so
/// a file that is not UTF-8 matches the hash its read answered.
fn check_hash(existing: Option<&[u8]>, expected: &str) -> Result<(), VaultError> {
    let Some(raw) = existing else {
        return Err(refused(409, "gone", "The note was moved or deleted"));
    };
    let hash = content_hash(&String::from_utf8_lossy(raw));
    match hash.eq_ignore_ascii_case(expected) {
        true => Ok(()),
        false => Err(VaultError::Stale(hash)),
    }
}

/// `query_notes`' match: a scalar written as `wanted`, or a list holding one.
fn holds(value: &Value, wanted: &str) -> bool {
    let is = |v: &Value| match v {
        Value::String(s) => s == wanted,
        Value::Number(n) => n.to_string() == wanted,
        Value::Bool(b) => b.to_string() == wanted,
        _ => false,
    };
    match value {
        Value::Array(items) => items.iter().any(is),
        v => is(v),
    }
}

/// The text to write over a file that `had_bom` (a UTF-8 byte order mark) or not: a save keeps
/// the file's mark and never adds one; `None` (a new file) writes `new` as given.
fn keep_bom(had_bom: Option<bool>, new: String) -> String {
    let Some(had) = had_bom else { return new };
    let bare = new.strip_prefix('\u{feff}').unwrap_or(&new);
    if had {
        format!("\u{feff}{bare}")
    } else {
        bare.to_string()
    }
}

/// A file from a frontmatter typed in Markdown mode and a body, refused (`400 bad-frontmatter`,
/// nothing written) unless it reads back as that block (the index's rules) holding a mapping.
fn typed_note_file(text: &str, body: &str) -> Result<String, VaultError> {
    let raw = format!("{text}{body}");
    let bad = |why: &str| {
        refused(
            400,
            "bad-frontmatter",
            &format!("The frontmatter does not parse: {why}"),
        )
    };
    if frontmatter_text(&raw) != text {
        return Err(bad(
            "it must be one block, from `---` to `---`, at the start of the note",
        ));
    }
    match parse_note(&raw) {
        Ok(note) if note.frontmatter.is_object() => Ok(raw),
        Ok(_) => Err(bad("it is not a list of properties")),
        Err(why) => Err(bad(&why)),
    }
}

/// The UI's note save (`POST|PUT /api/notes`), as Node's `writeToWorkspace`.
pub struct Save<'a> {
    /// Markdown body, without frontmatter.
    pub body: &'a str,
    /// `None` keeps the frontmatter already in the file.
    pub frontmatter: Option<&'a Map<String, Value>>,
    /// Markdown mode (PRD-049 D17): the frontmatter as typed, fences included (`""`: none),
    /// written byte for byte once the file reads back with it; wins over `frontmatter`.
    pub frontmatter_text: Option<&'a str>,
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

/// `open_no_follow` for the sync engine: `None` only when nothing is at `path`; anything else
/// that keeps the file from being read (a permission, an I/O error, a symlink, a folder, a
/// symlinked parent) is an error, so an unreadable file is never taken for a deleted one.
pub(crate) fn sync_open(
    path: &Path,
) -> std::io::Result<Option<(std::fs::File, std::fs::Metadata)>> {
    let not_regular = || std::io::Error::other("not a regular file (a symlink or a folder)");
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
        Ok(meta) if !meta.is_file() => return Err(not_regular()),
        Ok(_) => {}
    }
    if !real_parent(path) {
        return Err(std::io::Error::other("its folder is a symlink"));
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(
        &mut options,
        libc::O_NOFOLLOW | libc::O_NONBLOCK,
    );
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::custom_flags(&mut options, 0x0020_0000);
    let file = match options.open(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        file => file?,
    };
    let meta = file.metadata()?;
    #[cfg(windows)]
    if std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0 {
        return Err(not_regular());
    }
    if !meta.is_file() {
        return Err(not_regular());
    }
    Ok(Some((file, meta)))
}

/// The most templates `template_files` lists.
const MAX_TEMPLATES: usize = 1_000;
/// The largest template `template_file` answers.
const MAX_TEMPLATE_BYTES: u64 = 1024 * 1024;

/// `template_files`'s walk of `dir` (under `root`); symlinks are never entered nor listed. An
/// unreadable subfolder or entry is skipped and counted in `skipped` (its first error kept).
fn walk_templates(
    root: &Path,
    dir: &Path,
    files: &mut Vec<(String, u64)>,
    skipped: &mut (usize, Option<String>),
) -> std::io::Result<()> {
    fn skip(skipped: &mut (usize, Option<String>), what: &Path, e: std::io::Error) {
        skipped.0 += 1;
        skipped
            .1
            .get_or_insert_with(|| format!("{}: {e}", what.display()));
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                skip(skipped, dir, e);
                continue;
            }
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || IGNORED_DIRS.contains(&name.as_str()) {
            continue;
        }
        let kind = match entry.file_type() {
            Ok(kind) => kind,
            Err(e) => {
                skip(skipped, &entry.path(), e);
                continue;
            }
        };
        if kind.is_dir() {
            if let Err(e) = walk_templates(root, &entry.path(), files, skipped) {
                skip(skipped, &entry.path(), e);
            }
        } else if kind.is_file() && name.ends_with(".md") {
            // Gone since `read_dir` listed it: skip it.
            if let Ok(meta) = entry.metadata() {
                files.push((relative(root, &entry.path()), meta.len()));
            }
        }
    }
    Ok(())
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
/// but the folder marker and `OS_JUNK`, a file neither note, attachment nor HTML page.
fn holds_unknown(dir: &Path) -> std::io::Result<bool> {
    let shown = |name: &str, kind: &std::fs::FileType| {
        !name.starts_with('.')
            && (kind.is_dir()
                || kind.is_file()
                    && (name.ends_with(".md") || is_attachment(name) || is_page(name)))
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
// Runs under the folder lock (`Vault::open`, ADR-034 § 5) when the caller locks: `serve` and
// `fluffmind mcp` do, so no second process is mid-rename here.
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

/// Renames without ever replacing an entry (`fsio::rename_noreplace`: one created meanwhile by
/// another program is a 409 too), creating the target's folders. A target naming the source
/// itself (`same`) goes through a temp name (`rename_via_temp`).
fn move_blocking(
    root: &Path,
    warned: &AtomicBool,
    (from, to, same): (&Path, &Path, bool),
) -> Result<(), VaultError> {
    let moved = (|| {
        if let Some(dir) = to.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let rename = |a: &Path, b: &Path| crate::fsio::rename_noreplace(a, b, warned);
        if !same {
            return rename(from, to);
        }
        // A case or Unicode variant of the same name: one step where the file system takes it
        // (APFS does), else through the temp name.
        match rename(from, to) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            done => return done,
        }
        let temp = crate::fsio::temp_path(from.parent().unwrap_or(root));
        let journal = root.join(format!("{RENAME_JOURNAL}{}.tmp", std::process::id()));
        let entry = serde_json::to_string(&RenameJournal {
            temp: relative(root, &temp),
            to: relative(root, to),
        })
        .map_err(std::io::Error::other)?;
        rename_via_temp(&rename, (from, &temp, to), &journal, &entry)
    })();
    moved.map_err(|e| match e.kind() {
        ErrorKind::AlreadyExists => taken(),
        _ => e.into(),
    })
}

fn bytes_hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// `path` with its deepest existing folder in its case on disk (where the file system folds
/// case, a target typed `DOCS/b` lands in `Docs/b`), the rest as written. The last segment is
/// never looked up: a case-only rename names the source itself.
fn landing(path: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut probe = path;
    loop {
        if let Some(name) = probe.file_name() {
            rest.push(name.to_os_string());
        }
        match probe.parent() {
            Some(parent) => probe = parent,
            None => return path.to_path_buf(),
        }
        if let Ok(real) = std::fs::canonicalize(probe) {
            return rest.iter().rev().fold(real, |p, name| p.join(name));
        }
    }
}

/// A move cut short (ADR-028 § 5): the move, and each file to swap in once it is done.
#[derive(Serialize, Deserialize)]
struct MoveJournal {
    from: String,
    to: String,
    folder: bool,
    /// One attachment moved alone (ADR-029 § 3): `from` and `to` are its paths. Absent from a
    /// journal written before it.
    #[serde(default)]
    file: bool,
    /// Set (and synced) right after the rename.
    moved: bool,
    files: Vec<JournalFile>,
}

/// Vault-relative, `/`-separated; hashes are sha256 hex.
#[derive(Serialize, Deserialize)]
struct JournalFile {
    /// The note after the move.
    path: String,
    /// Its new text, staged before the move, and where that temp is after the move.
    staged: String,
    temp: String,
    old: String,
    new: String,
}

/// One note the move rewrites.
struct Rewrite {
    /// Its id and file after the move; its file before.
    id: String,
    path: PathBuf,
    before: PathBuf,
    old: Vec<u8>,
    new: String,
    links: usize,
    /// Its staged temp, before and after the move.
    staged: PathBuf,
    temp: PathBuf,
}

/// A move and its link rewrite (ADR-028 § 5), run off the async runtime under the vault lock.
struct Job {
    /// The vault lock, released when the job ends, whatever became of its caller.
    _held: OwnedMutexGuard<()>,
    /// Plan and stage end within `options.budget` from here (`503 too-slow`, nothing moved),
    /// under the relay's 30 s; the swap is renames only.
    started: Instant,
    root: PathBuf,
    index: Arc<Index>,
    racy: Arc<AtomicBool>,
    options: MoveOptions,
    /// As requested (the rename's arguments).
    from: PathBuf,
    to: PathBuf,
    same: bool,
    /// The source's canonical path.
    real: PathBuf,
    kind: Kind,
    /// Who moves: the author of the notes rewritten, for the version store.
    actor: Actor,
    history: Option<Sink>,
}

fn too_slow() -> VaultError {
    refused(
        503,
        "too-slow",
        "Nothing was moved: rewriting the links would take too long",
    )
}

impl Job {
    /// Plan, stage, journal, move, swap.
    fn run(self) -> Result<Relinked, VaultError> {
        let target = landing(&self.to);
        let id = |path: &Path| {
            let rel = relative(&self.root, path);
            match self.kind {
                Kind::Note => rel.strip_suffix(".md").unwrap_or(&rel).to_string(),
                Kind::Folder | Kind::File => rel,
            }
        };
        let mv = Move {
            from: id(&self.real),
            to: id(&target),
            kind: self.kind,
        };
        let (mut files, mut skipped) = self.plan(&mv)?;
        let journal = self.root.join(MOVE_JOURNAL);
        let mut record = MoveJournal {
            from: mv.from.clone(),
            to: mv.to.clone(),
            folder: self.kind == Kind::Folder,
            file: self.kind == Kind::File,
            moved: false,
            files: Vec::new(),
        };
        let staged = self.stage(&mut files, &target).and_then(|()| {
            record.files = files.iter().map(|f| self.entry(f)).collect();
            match files.is_empty() {
                true => Ok(()),
                false => Ok(write_synced(&journal, &record)?),
            }
        });
        let moved = staged.and_then(|()| {
            move_blocking(&self.root, &self.racy, (&self.from, &self.to, self.same))
        });
        if let Err(e) = moved {
            for f in &files {
                let _ = std::fs::remove_file(&f.staged);
            }
            let _ = std::fs::remove_file(&journal);
            return Err(e);
        }
        if !files.is_empty() {
            record.moved = true;
            // Not recorded: undone now rather than left for a recovery that might not see it.
            if let Err(e) = write_synced(&journal, &record) {
                return Err(self.roll_back(&files, &[], &journal, e));
            }
        }
        #[cfg(test)]
        for (path, text) in EDITS_BEFORE_SWAP.lock().unwrap().iter() {
            if path.starts_with(&self.root) {
                std::fs::write(path, text)?;
            }
        }
        let mut written = Vec::new();
        for (i, f) in files.iter().enumerate() {
            let swapped = match self.options.fail_swap_at == Some(i) {
                true => Err(std::io::Error::other("a swap failure the test asked for")),
                false => swap(f),
            };
            match swapped {
                Ok(true) => {
                    self.index.note_changed(&f.path);
                    written.push(f);
                }
                Ok(false) => {
                    eprintln!(
                        "fluffmind: move: \"{}\" changed on disk meanwhile: its links are not rewritten",
                        f.id
                    );
                    let _ = std::fs::remove_file(&f.temp);
                    skipped.push((f.id.clone(), "changed"));
                }
                Err(e) => return Err(self.roll_back(&files, &written, &journal, e)),
            }
        }
        let _ = std::fs::remove_file(&journal);
        // Only once nothing can be rolled back; the lock is still held.
        if let Some(history) = &self.history {
            if self.kind != Kind::File {
                let path = |id: &str| match self.kind {
                    Kind::Note => format!("{id}.md"),
                    _ => id.to_string(),
                };
                let folder = self.kind == Kind::Folder;
                history.moved(path(&record.from), path(&record.to), folder);
            }
            for f in &written {
                let note = format!("{}.md", f.id);
                history.written(note, Some(&f.old), f.new.as_bytes(), &self.actor, None);
            }
        }
        Ok(Relinked {
            links: written.iter().map(|f| f.links).sum(),
            notes: written.into_iter().map(|f| f.id.clone()).collect(),
            skipped,
        })
    }

    /// Read-only: every note's new text, within the budget (ADR-028 § 5).
    fn plan(&self, mv: &Move) -> Result<(Vec<Rewrite>, Vec<Skipped>), VaultError> {
        let started = self.started;
        let (before, failed) = self.index.relink_inputs()?;
        // A note titled by its file name gets the new one.
        let title = (self.kind == Kind::Note)
            .then(|| read_lossy(&self.real).ok())
            .flatten()
            .and_then(|raw| parse_note(&raw).ok())
            .map(|note| title_or_file_name(note.title, &mv.to));
        let after = before.after(mv, title);
        let relink = Relink::new(mv, &before, &after);
        let (mut files, mut skipped) = (Vec::new(), Vec::new());
        for id in before.notes.iter().map(|(id, _)| id).chain(&failed) {
            if started.elapsed() >= self.options.budget {
                return Err(too_slow());
            }
            let before_path = self.root.join(format!("{id}.md"));
            let after_id = mv.note(id).unwrap_or_else(|| id.clone());
            // A note not read is not checked: reported, never assumed link-free.
            let unread = match std::fs::symlink_metadata(&before_path) {
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                Err(_) => Some("unreadable"),
                Ok(meta) if meta.is_symlink() || !meta.is_file() => Some("symlink"),
                Ok(meta) if meta.len() > MAX_NOTE_BYTES => Some("too-large"),
                Ok(_) => None,
            };
            let raw = match unread {
                None => std::fs::read(&before_path).map_err(|_| "unreadable"),
                Some(why) => Err(why),
            };
            let (plan, raw) = match raw {
                Ok(raw) => (relink.plan(id, &raw), raw),
                Err(why) => (Plan::Skipped(why), Vec::new()),
            };
            match plan {
                Plan::Same => {}
                Plan::Skipped(why) => {
                    eprintln!("fluffmind: move: \"{after_id}\" is not rewritten: {why}");
                    skipped.push((after_id, why));
                }
                Plan::Edited { text, links } => files.push(Rewrite {
                    path: self.root.join(format!("{after_id}.md")),
                    id: after_id,
                    before: before_path,
                    old: raw,
                    new: text,
                    links,
                    staged: PathBuf::new(),
                    temp: PathBuf::new(),
                }),
            }
        }
        Ok((files, skipped))
    }

    /// Each new text in a temp file next to the file it replaces: inside a moved folder, it
    /// travels with the folder's rename.
    fn stage(&self, files: &mut [Rewrite], target: &Path) -> Result<(), VaultError> {
        for f in files.iter_mut() {
            if self.started.elapsed() >= self.options.budget {
                return Err(too_slow());
            }
            f.staged = crate::fsio::temp_path(f.before.parent().unwrap_or(&self.root));
            f.temp = match (self.kind == Kind::Folder, f.staged.strip_prefix(&self.real)) {
                (true, Ok(rest)) => target.join(rest),
                _ => f.staged.clone(),
            };
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&f.staged)?;
            file.write_all(f.new.as_bytes())?;
            file.sync_all()?;
        }
        Ok(())
    }

    fn entry(&self, f: &Rewrite) -> JournalFile {
        let rel = |path: &Path| relative(&self.root, path);
        JournalFile {
            path: rel(&f.path),
            staged: rel(&f.staged),
            temp: rel(&f.temp),
            old: bytes_hash(&f.old),
            new: bytes_hash(f.new.as_bytes()),
        }
    }

    /// A swap failed (ADR-028 § 5): the files already swapped get their bytes back, the temps
    /// go, the item goes back; `500 move-failed`, saying what could not be undone.
    fn roll_back(
        &self,
        files: &[Rewrite],
        written: &[&Rewrite],
        journal: &Path,
        error: std::io::Error,
    ) -> VaultError {
        let mut left = Vec::new();
        for f in written {
            if let Err(e) = restore(f) {
                left.push(format!("{} ({e})", f.id));
            }
        }
        for f in files {
            let _ = std::fs::remove_file(&f.temp);
        }
        if let Err(e) = move_blocking(&self.root, &self.racy, (&self.to, &self.from, self.same)) {
            left.push(format!("the move itself ({e:?})"));
        }
        let _ = std::fs::remove_file(journal);
        let message = match left.is_empty() {
            true => format!("The move failed ({error}) and was undone"),
            false => {
                let left = left.join(", ");
                eprintln!("fluffmind: WARNING: a failed move could not undo: {left}");
                format!("The move failed ({error}); not undone: {left}")
            }
        };
        refused(500, "move-failed", &message)
    }
}

/// `record` in `path`, synced, through a temp file next to it.
fn write_synced(path: &Path, record: &MoveJournal) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(record).map_err(std::io::Error::other)?;
    let temp = crate::fsio::temp_path(path.parent().unwrap_or(Path::new(".")));
    let written = std::fs::File::create(&temp)
        .and_then(|mut file| file.write_all(&bytes).and_then(|()| file.sync_all()))
        .and_then(|()| std::fs::rename(&temp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written
}

/// Swaps one staged file in, unless the note changed on disk since the plan (`false`).
fn swap(f: &Rewrite) -> std::io::Result<bool> {
    match std::fs::read(&f.path) {
        Ok(current) if current == f.old => {}
        Ok(_) => return Ok(false),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    }
    std::fs::rename(&f.temp, &f.path)?;
    Ok(true)
}

/// A swapped note's bytes back (a rollback).
fn restore(f: &Rewrite) -> std::io::Result<()> {
    let temp = crate::fsio::temp_path(f.path.parent().unwrap_or(Path::new(".")));
    let written = std::fs::write(&temp, &f.old).and_then(|()| std::fs::rename(&temp, &f.path));
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written
}

/// Whether `path`'s folder lists an entry spelled exactly as its last segment (a case-only
/// rename leaves the other spelling findable where case folds).
fn named_exactly(path: &Path) -> bool {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return false;
    };
    std::fs::read_dir(dir).is_ok_and(|entries| entries.flatten().any(|e| e.file_name() == name))
}

/// Finishes a move a crash cut short (ADR-028 § 5): before its rename, its temps go; after it,
/// each file still at its old text is swapped (rolled forward), one at its new text is done, one
/// edited since is left; then the journal goes. An unreadable journal is kept aside, logged.
fn recover_move(root: &Path) {
    let path = root.join(MOVE_JOURNAL);
    let text = match std::fs::read(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return,
        Err(e) => {
            eprintln!("fluffmind: WARNING: move journal {}: {e}", path.display());
            return;
        }
    };
    let join = |rel: &str| join_relative(root, rel, "Move journal").ok();
    let journal = serde_json::from_slice::<MoveJournal>(&text)
        .ok()
        .and_then(|journal| {
            let file = |id: &str| match journal.folder || journal.file {
                true => join(id),
                false => join(&format!("{id}.md")),
            };
            // A crash between the rename and the journal's `moved` leaves the disk saying it.
            let moved = journal.moved
                || (!named_exactly(&file(&journal.from)?) && named_exactly(&file(&journal.to)?));
            let files = journal
                .files
                .into_iter()
                .map(|f| Some((join(&f.path)?, join(&f.staged)?, join(&f.temp)?, f)))
                .collect::<Option<Vec<_>>>()?;
            Some((moved, files))
        });
    let Some((moved, files)) = journal else {
        let broken = root.join(MOVE_JOURNAL_BROKEN);
        let _ = std::fs::rename(&path, &broken);
        eprintln!(
            "fluffmind: WARNING: unreadable move journal kept as {}: nothing was changed",
            broken.display()
        );
        return;
    };
    if !moved {
        for (_, staged, _, _) in &files {
            let _ = std::fs::remove_file(staged);
        }
        let _ = std::fs::remove_file(&path);
        eprintln!("fluffmind: a move cut short before its rename was discarded");
        return;
    }
    for (note, _, temp, f) in &files {
        let current = std::fs::read(note).ok().map(|bytes| bytes_hash(&bytes));
        if current.as_deref() == Some(f.old.as_str()) && temp.is_file() {
            match std::fs::rename(temp, note) {
                Ok(()) => eprintln!("fluffmind: {}: links rewritten (a move cut short)", f.path),
                Err(e) => eprintln!("fluffmind: WARNING: {}: not rewritten ({e})", f.path),
            }
        } else if current.as_deref() != Some(f.new.as_str()) {
            eprintln!(
                "fluffmind: WARNING: {}: changed since a move cut short, its links are left",
                f.path
            );
        }
        let _ = std::fs::remove_file(temp);
    }
    let _ = std::fs::remove_file(&path);
    eprintln!("fluffmind: a move cut short was finished");
}

/// Removes the `.fluffmind-*.tmp` files under `root` older than `TEMP_AGE` at `now` (a write
/// cut short); the journals are left to their recovery.
fn sweep_temps(root: &Path, now: SystemTime) {
    let journal = |name: &str| {
        name.starts_with(RENAME_JOURNAL) || name.starts_with(".fluffmind-move.journal")
    };
    let (mut swept, mut stack) = (0, vec![root.to_path_buf()]);
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() && !IGNORED_DIRS.contains(&name.as_str()) {
                stack.push(entry.path());
            }
            let old = entry
                .metadata()
                .and_then(|meta| meta.modified())
                .is_ok_and(|modified| now.duration_since(modified).is_ok_and(|age| age > TEMP_AGE));
            if kind.is_file()
                && name.starts_with(".fluffmind-")
                && name.ends_with(".tmp")
                && !journal(&name)
                && old
                && std::fs::remove_file(entry.path()).is_ok()
            {
                swept += 1;
            }
        }
    }
    if swept > 0 {
        eprintln!(
            "fluffmind: {swept} old temp file(s) removed from {}",
            root.display()
        );
    }
}

impl Vault {
    /// Starts the vault's file watcher; the index itself is built on first use. `moves`:
    /// `MoveOptions::default()` but in tests (`folds_case` overrides the file system probe).
    /// With `locks`, the folder is locked first, before anything is written in it (another
    /// process holding it: `Err`). A move cut short is finished then (ADR-028 § 5), and old temp
    /// files are removed.
    pub fn open(
        path: &Path,
        content_roots: Vec<String>,
        moves: MoveOptions,
        locks: Option<&crate::writer::FolderLocks>,
    ) -> Result<Self, String> {
        let root =
            std::fs::canonicalize(path).map_err(|e| format!("Vault {}: {e}", path.display()))?;
        if !root.is_dir() {
            return Err(format!("Vault {} is not a directory", path.display()));
        }
        // The lock first (its key is read without writing), then the rest, all before the
        // watcher starts, so it never sees their files.
        let folder = match locks {
            Some(locks) => locks.acquire(&root)?,
            None => None,
        };
        let folds_case = moves.folds_case.unwrap_or_else(|| probe_folds_case(&root));
        recover_renames(&root);
        recover_move(&root);
        sweep_temps(&root, SystemTime::now());
        Ok(Self {
            index: Arc::new(Index::open(root.clone(), content_roots.clone())),
            folds_case,
            root,
            lock: Arc::default(),
            content_roots,
            moves,
            racy: Arc::default(),
            _folder: folder,
            history: None,
            trash_required: false,
            trash_cap: TRASH_CAP,
        })
    }

    /// The most bytes one delete keeps (`Config::trash_cap`).
    pub(crate) fn with_trash_cap(mut self, cap: u64) -> Self {
        self.trash_cap = cap;
        self
    }

    /// The store did not open: deletes are refused unless permanent.
    pub(crate) fn requiring_trash(mut self) -> Self {
        self.trash_required = true;
        self
    }

    /// Keeps `files` before the caller removes them (ADR-036 § 6, fail closed). Nothing is kept
    /// of a permanent delete, or without a data dir.
    async fn to_trash(
        &self,
        (kind, path): (&'static str, String),
        files: Vec<(String, &'static str)>,
        (actor, sync): (&Actor, Option<&str>),
        permanent: bool,
    ) -> Result<(), VaultError> {
        if permanent {
            return Ok(());
        }
        let Some(history) = &self.history else {
            if self.trash_required {
                return Err(refused(
                    503,
                    "no-trash",
                    "Recently deleted is not available: it can only be deleted permanently",
                ));
            }
            return Ok(());
        };
        history
            .keep(Capture {
                kind,
                path,
                files,
                actor: actor.clone(),
                sync: sync.map(str::to_string),
                cap: self.trash_cap,
            })
            .await
    }

    /// Puts trash entry `id` back (ADR-036 § 7), through the guards of the path that deleted it:
    /// at its path when free, else under a `(restored)` name. All of it, or nothing.
    pub(crate) async fn restore_trashed(
        &self,
        id: i64,
        actor: &Actor,
    ) -> Result<Restored, VaultError> {
        let history = self
            .history
            .as_ref()
            .ok_or_else(|| VaultError::NotFound("Not found in Recently deleted".into()))?;
        let _guard = self.lock.lock().await;
        let entry = history.entry(id).await?;
        let folder = entry.kind == "folder";
        let mut made = Vec::new();
        let mut written: Vec<Written> = Vec::new();
        let result = self.write_restored(&entry, &mut made, &mut written).await;
        let result = match result {
            Ok(path) => {
                let notes = written
                    .iter()
                    .filter_map(|w| w.note.map(|note| (note, w.rel.clone())))
                    .collect();
                history.reattach(entry.id, notes).await.map(|()| path)
            }
            error => error,
        };
        let path = match result {
            Ok(path) => path,
            Err(error) => {
                let files: Vec<PathBuf> = written.into_iter().map(|w| w.full).collect();
                undo_restore(&files, &made).await;
                return Err(error);
            }
        };
        let mut files = Vec::new();
        for Written {
            full,
            rel,
            kind,
            bytes,
            ..
        } in written
        {
            self.index.note_changed(&full);
            if kind == "note" {
                history.written(rel.clone(), None, &bytes, actor, None);
            }
            files.push((rel, kind));
        }
        if folder || !made.is_empty() {
            self.index.tree_changed();
        }
        Ok(Restored {
            renamed: path != entry.path,
            path,
            folder,
            files,
        })
    }

    /// The file work of `restore_trashed`; returns where the entry landed. `made` and `written`
    /// say what exists so far, for the caller to undo.
    async fn write_restored(
        &self,
        entry: &Entry,
        made: &mut Vec<PathBuf>,
        written: &mut Vec<Written>,
    ) -> Result<String, VaultError> {
        let history = self.history.as_ref().ok_or_else(taken)?;
        let folder = entry.kind == "folder";
        for n in 0..1000 {
            let base = restored_name(&entry.path, n, folder);
            let target = self.restore_path(&base, entry.sync).await?;
            if folder {
                if let Some(parent) = target.parent() {
                    make_dirs(parent, made).await?;
                }
                match tokio::fs::create_dir(&target).await {
                    Ok(()) => made.push(target),
                    Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(e.into()),
                }
            }
            for file in &entry.files {
                let rel = match folder {
                    true => {
                        let rest = file
                            .path
                            .strip_prefix(&format!("{}/", entry.path))
                            .ok_or_else(|| invalid("A file outside its deleted folder"))?;
                        format!("{base}/{rest}")
                    }
                    false => base.clone(),
                };
                let full = self.restore_path(&rel, entry.sync).await?;
                let bytes = history.blob(file.hash.clone()).await?;
                if let Some(parent) = full.parent() {
                    make_dirs(parent, made).await?;
                }
                match create_file(&full, &bytes).await {
                    Ok(()) => {}
                    Err(e) if !folder && e.kind() == ErrorKind::AlreadyExists => break,
                    Err(e) => return Err(e.into()),
                }
                written.push(Written {
                    full,
                    rel,
                    note: file.note,
                    kind: file.kind.clone(),
                    bytes,
                });
            }
            if folder || !written.is_empty() {
                return Ok(base);
            }
        }
        Err(taken())
    }

    /// `rel` as a restore may write it: a sync delete's by the sync guards, else a create's.
    async fn restore_path(&self, rel: &str, sync: bool) -> Result<PathBuf, VaultError> {
        if !sync {
            self.writable(rel)?;
            return self
                .contained(join_relative(&self.root, rel, "Path")?)
                .await;
        }
        let path = self.sync_path(rel)?;
        if !self.real_ancestor(&path).await? {
            return Err(refused(
                409,
                "symlink",
                "A symlink or a symlinked folder is never synced",
            ));
        }
        self.contained(path).await
    }

    /// Versions of this vault's notes go to `history`, under `vault` and this folder.
    pub(crate) fn with_history(
        mut self,
        history: &History,
        vault: &str,
        identities: Identities,
    ) -> Self {
        let ctx = VaultCtx {
            id: vault.to_string(),
            root: self.root.clone(),
            folds_case: self.folds_case,
            lock: self.lock.clone(),
            identities,
        };
        self.history = Some(Sink::new(history.clone(), ctx));
        self
    }

    pub(crate) fn history(&self) -> Option<&Sink> {
        self.history.as_ref()
    }

    /// The write of note `id` is on disk: what it replaced goes to the version store.
    fn record(&self, id: &str, old: Option<&[u8]>, new: &str, actor: &Actor) {
        if let Some(history) = &self.history {
            history.written(
                format!("{}.md", id.trim()),
                old,
                new.as_bytes(),
                actor,
                None,
            );
        }
    }

    /// `fold_path` on this vault's file system.
    pub(crate) fn fold(&self, path: &str) -> String {
        fold_path(self.folds_case, path)
    }

    /// The canonical folder of the vault.
    pub(crate) fn root(&self) -> &Path {
        &self.root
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

    /// Moves `from` to `to` and rewrites the links of the vault (ADR-028 § 5), under the vault
    /// lock: `held`, owned by the job, so a caller that goes away never releases it while files
    /// are still swapped. `real` is the source's canonical path, `same` whether `to` names it
    /// (`check_move`), `started` when the move was asked (the budget counts from there).
    async fn relocate(
        &self,
        held: OwnedMutexGuard<()>,
        (from, to, same): (&Path, &Path, bool),
        (real, started): (PathBuf, Instant),
        (kind, actor): (Kind, &Actor),
    ) -> Result<Relinked, VaultError> {
        let job = Job {
            _held: held,
            history: self.history.clone(),
            actor: actor.clone(),
            started,
            root: self.root.clone(),
            index: self.index.clone(),
            racy: self.racy.clone(),
            options: self.moves.clone(),
            from: from.to_path_buf(),
            to: to.to_path_buf(),
            same,
            real,
            kind,
        };
        tokio::task::spawn_blocking(move || job.run())
            .await
            .map_err(std::io::Error::other)?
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

    /// `list_notes` with each note's body tags (the UI list only).
    pub async fn list_tagged(&self) -> Result<TaggedList, VaultError> {
        self.with_index(Index::list_tagged).await
    }

    /// An indexed note with its body and resolved links.
    pub async fn read_note(&self, id: &str) -> Result<NoteRead, VaultError> {
        let path = self.note_path(id).await?;
        let id = id.trim().to_string();
        self.with_index(move |index| index.read(&id, &path))
            .await?
            .ok_or_else(|| VaultError::NotFound("Note not found".into()))
    }

    /// The agents' `query_notes` (PRD-052 § 1): indexed notes under `folder` (`""`: all) whose
    /// frontmatter `key` is `value` (a scalar written as that text, or a list holding one), by
    /// id, each re-read from disk with the hash of the file read; at most `limit` notes or
    /// `max_bytes` read, and whether more matched. The index's rules apply: content roots, no
    /// symlink, a frontmatter that does not parse (`---js`) is no note.
    pub async fn query_notes(
        &self,
        folder: &str,
        filter: Option<(String, String)>,
        limit: usize,
        max_bytes: usize,
    ) -> Result<(Vec<(NoteSummary, String)>, bool), VaultError> {
        let folder = folder.trim().trim_end_matches('/');
        if !folder.is_empty() {
            join_relative(&self.root, folder, "Folder")?;
        }
        let prefix = format!("{folder}/");
        let wanted = |frontmatter: &Value| match &filter {
            Some((key, value)) => frontmatter.get(key).is_some_and(|v| holds(v, value)),
            None => true,
        };
        let (notes, _) = self.list_notes().await?;
        let mut found: Vec<NoteSummary> = notes
            .into_iter()
            .filter(|n| (folder.is_empty() || n.id.starts_with(&prefix)) && wanted(&n.frontmatter))
            .collect();
        found.sort_by(|a, b| a.id.cmp(&b.id));
        let root = self.root.clone();
        let mut rows = Vec::new();
        let mut read = 0;
        for note in found {
            if rows.len() == limit || read >= max_bytes {
                return Ok((rows, true));
            }
            let path = root.join(format!("{}.md", note.id));
            let raw = tokio::task::spawn_blocking(move || read_lossy(&path))
                .await
                .map_err(std::io::Error::other)?;
            // Changed or gone since the index saw it: answered as it is now, or left out.
            let Ok(raw) = raw else { continue };
            read += raw.len();
            let Ok(parsed) = parse_note(&raw) else {
                continue;
            };
            if !wanted(&parsed.frontmatter) {
                continue;
            }
            let hash = content_hash(&raw);
            let summary = NoteSummary {
                title: title_or_file_name(parsed.title, &note.id),
                id: note.id,
                frontmatter: parsed.frontmatter,
            };
            rows.push((summary, hash));
        }
        Ok((rows, false))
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

    /// Every HTML page `(path, size)` of the index, sorted by path.
    pub async fn pages(&self) -> Result<Vec<(String, u64)>, VaultError> {
        self.with_index(Index::pages).await
    }

    /// An indexed HTML page (ADR-033), opened once with `open_attachment`'s containment.
    pub async fn open_page(
        &self,
        rel: &str,
    ) -> Result<(std::fs::File, std::fs::Metadata), VaultError> {
        let path = join_relative(&self.root, rel, "Page path")?;
        let rel = rel.trim().to_string();
        let not_found = || VaultError::NotFound("Page not found".into());
        if !is_page(&rel) || !self.with_index(move |index| index.has_page(&rel)).await? {
            return Err(not_found());
        }
        tokio::task::spawn_blocking(move || open_no_follow(&path))
            .await
            .map_err(std::io::Error::other)?
            .ok_or_else(not_found)
    }

    /// Saves an HTML page over itself (ADR-033, PRD-051 edit) with a note write's guards: inside
    /// the content roots and indexed (no dot segment, no symlink), its BOM kept and never added.
    /// Never creates: a missing page is `409 gone`, another content `409 conflict` (`Stale`).
    /// `_held` is the vault lock, held by the caller around its own checks. Returns the new hash
    /// and whether the file grew.
    pub async fn write_page(
        &self,
        _held: &OwnedMutexGuard<()>,
        rel: &str,
        text: &str,
        expected: &str,
    ) -> Result<(String, bool), VaultError> {
        self.writable(rel)?;
        let path = join_relative(&self.root, rel, "Page path")?;
        if let Err(e) = tokio::fs::symlink_metadata(&path).await {
            if e.kind() == ErrorKind::NotFound {
                return Err(refused(409, "gone", "The page was moved or deleted"));
            }
        }
        let (file, meta) = self.open_page(rel).await?;
        if meta.len() > MAX_PAGE {
            return Err(page_too_large());
        }
        let current = read_page(file, meta.len()).await?;
        let hash = page_hash(&current);
        if !hash.eq_ignore_ascii_case(expected) {
            return Err(VaultError::Stale(hash));
        }
        let had_bom = current.starts_with("\u{feff}".as_bytes());
        let content = keep_bom(Some(had_bom), text.to_string());
        // The cap counts what would be served (H8b).
        if content.len() as u64 > MAX_PAGE {
            return Err(page_too_large());
        }
        write_atomic(&path, content.as_bytes()).await?;
        self.index.note_changed(&path);
        Ok((page_hash(content.as_bytes()), content.len() > current.len()))
    }

    /// Every `.md` file under the templates folder `folder` (PRD-049 § 9 D12), indexed or not
    /// (a template's `date: {{date}}` is no valid YAML): `(vault-relative path, size)` sorted by
    /// path, at most `MAX_TEMPLATES`. The note walk's rules: content roots, no symlink (the
    /// folder included), no dot segment. A missing folder is empty.
    pub async fn template_files(&self, folder: &str) -> Result<Vec<(String, u64)>, VaultError> {
        let dir = join_relative(&self.root, folder, "Templates folder")?;
        if !in_content_roots(folder, &self.content_roots) || !self.resolves(&dir).await {
            return Ok(Vec::new());
        }
        // Its case on disk (where case folds), as the index names its files.
        let dir = tokio::fs::canonicalize(&dir).await?;
        let root = self.root.clone();
        let mut files = tokio::task::spawn_blocking(move || {
            let mut files = Vec::new();
            let mut skipped = (0, None);
            walk_templates(&root, &dir, &mut files, &mut skipped)?;
            if let (n, Some(first)) = skipped {
                eprintln!("fluffmind: templates listing skipped {n} unreadable entries ({first})");
            }
            Ok::<_, std::io::Error>(files)
        })
        .await
        .map_err(std::io::Error::other)??;
        files.sort();
        files.truncate(MAX_TEMPLATES);
        Ok(files)
    }

    /// The text of one of `template_files`, as written: not found outside the folder, on a dot
    /// segment or through a symlink (opened without following one); over
    /// `MAX_TEMPLATE_BYTES` is refused (413).
    pub async fn template_file(&self, folder: &str, rel: &str) -> Result<String, VaultError> {
        let path = join_relative(&self.root, rel, "Template path")?;
        let not_found = || VaultError::NotFound("Template not found".into());
        let inside = self
            .fold(rel)
            .starts_with(&format!("{}/", self.fold(folder)));
        if !inside
            || !rel.ends_with(".md")
            || !in_content_roots(rel, &self.content_roots)
            || rel
                .split('/')
                .any(|s| s.starts_with('.') || IGNORED_DIRS.contains(&s))
        {
            return Err(not_found());
        }
        let bytes = tokio::task::spawn_blocking(move || {
            use std::io::Read;
            let (file, _) = open_no_follow(&path)?;
            let mut bytes = Vec::new();
            file.take(MAX_TEMPLATE_BYTES + 1)
                .read_to_end(&mut bytes)
                .ok()
                .map(|_| bytes)
        })
        .await
        .map_err(std::io::Error::other)?
        .ok_or_else(not_found)?;
        if bytes.len() as u64 > MAX_TEMPLATE_BYTES {
            return Err(refused(413, "too-large", "A template is at most 1 MiB"));
        }
        // Invalid UTF-8 is replaced, as when a note is read.
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// The folder an upload goes to: `<folder>/attachments/` when the SPA names the note's
    /// folder (ADR-029 § 1), else `default_attachment_folder`. `(absolute, vault-relative)`.
    ///
    /// `folder` must exist (404 otherwise: only `attachments/` is ever created), sit in the
    /// content roots and hold no dot segment (400 `hidden`); it and its `attachments/` must
    /// resolve to themselves (409 `symlink`).
    pub async fn attachment_folder(
        &self,
        folder: Option<&str>,
    ) -> Result<(PathBuf, String), VaultError> {
        let Some(folder) = folder.map(str::trim).filter(|f| !f.is_empty()) else {
            return self.default_attachment_folder().await;
        };
        let dir = join_relative(&self.root, folder, "Folder")?;
        if folder.split('/').any(|segment| segment.starts_with('.')) {
            return Err(refused(
                400,
                "hidden",
                "Files are never added to a hidden folder (a name starting with \".\")",
            ));
        }
        self.writable(&format!("{folder}/attachments"))?;
        let symlink = || refused(409, "symlink", "The folder is a symlink or under one");
        match tokio::fs::symlink_metadata(&dir).await {
            Ok(meta) if meta.is_symlink() => return Err(symlink()),
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(VaultError::NotFound("Folder not found".into())),
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return Err(VaultError::NotFound("Folder not found".into()))
            }
            Err(e) => return Err(e.into()),
        }
        if !self.resolves(&dir).await {
            return Err(symlink());
        }
        let path = dir.join("attachments");
        match tokio::fs::symlink_metadata(&path).await {
            Ok(meta) if meta.is_symlink() => return Err(symlink()),
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(not_a_folder()),
            Err(e) if e.kind() == ErrorKind::NotFound => match tokio::fs::create_dir(&path).await {
                Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e.into()),
                _ => {}
            },
            Err(e) => return Err(e.into()),
        }
        // Its case on disk (where case folds), as the index names its files.
        let real = tokio::fs::canonicalize(&path).await?;
        if !self.same_path(&real, &path) {
            return Err(symlink());
        }
        let rel = relative(&self.root, &real);
        Ok((real, rel))
    }

    /// The folder uploads go to without a `folder` (ADR-026 § 1): `attachments/` at the root, or
    /// inside the first content root (PRD-046 Q1), created on first use. Refused (409) when it,
    /// or a folder above it, is a symlink or not a folder.
    async fn default_attachment_folder(&self) -> Result<(PathBuf, String), VaultError> {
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
    /// Kept in the trash first, unless `permanent`.
    pub async fn delete_attachment(
        &self,
        rel: &str,
        actor: &Actor,
        permanent: bool,
    ) -> Result<(), VaultError> {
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
        let kept = self.indexed(&path).await.0;
        let files = vec![(kept.clone(), "attachment")];
        self.to_trash(("attachment", kept), files, (actor, None), permanent)
            .await?;
        tokio::fs::remove_file(&path).await?;
        self.index.note_changed(&path);
        Ok(())
    }

    /// Moves or renames one indexed attachment and rewrites the links to it (ADR-029 § 3,
    /// through ADR-028's job). The new file name is sanitized as an upload's; its extension must
    /// stay (any case: the type was sniffed for it), else 400 `extension`; a missing target
    /// folder is created. Returns the new path as the index names it, and the links rewritten.
    pub async fn rename_attachment(
        &self,
        path: &str,
        new_path: &str,
        actor: &Actor,
    ) -> Result<(String, Relinked), VaultError> {
        let old = path.trim();
        join_relative(&self.root, old, "Attachment path")?;
        join_relative(&self.root, new_path, "New attachment path")?;
        hidden(old)?;
        hidden(new_path)?;
        if !is_attachment(old) {
            return Err(VaultError::NotFound("Attachment not found".into()));
        }
        let (dir, name) = match new_path.trim().rsplit_once('/') {
            Some((dir, name)) => (Some(dir), name),
            None => (None, new_path.trim()),
        };
        let name = sanitize_name(name);
        let new = match dir {
            Some(dir) => format!("{dir}/{name}"),
            None => name.clone(),
        };
        let extension = |path: &str| {
            let name = path.rsplit('/').next().unwrap_or(path);
            name.rsplit_once('.').map(|(_, ext)| ext.to_lowercase())
        };
        if extension(old) != extension(&new) {
            return Err(refused(
                400,
                "extension",
                "A file keeps its extension when it is renamed",
            ));
        }
        if new == old {
            return Err(invalid("New attachment path is unchanged"));
        }
        self.writable(old)?;
        self.writable(&new)?;
        let started = Instant::now();
        let held = self.lock.clone().lock_owned().await;
        let indexed = old.to_string();
        if !self
            .with_index(move |index| index.has_attachment(&indexed))
            .await?
        {
            return Err(VaultError::NotFound("Attachment not found".into()));
        }
        let from = self
            .contained(join_relative(&self.root, old, "Attachment path")?)
            .await?;
        let to = self
            .contained(join_relative(&self.root, &new, "New attachment path")?)
            .await?;
        let (real, same) = self.check_move(&from, &to, false).await?;
        let relinked = self
            .relocate(
                held,
                (&from, &to, same),
                (real.clone(), started),
                (Kind::File, actor),
            )
            .await?;
        let (landed_rel, landed) = self.indexed(&to).await;
        self.index.note_changed(&real);
        self.index.note_changed(&landed);
        Ok((landed_rel, relinked))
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
    /// Whether this very path, spaces and all, is inside the content roots: for a caller that
    /// uses the path as it is (an export, an import). `writable` judges the trimmed one.
    pub(crate) fn in_roots(&self, rel: &str) -> bool {
        in_content_roots(rel, &self.content_roots)
    }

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

    /// The whole file as given. With `expected` (an agent's `contentHash`, PRD-052 § 1) the file
    /// on disk must still have that hash (`Stale`), and a missing note is `409 gone`. Returns
    /// whether the note was created and the text written.
    pub async fn write_note(
        &self,
        id: &str,
        content: &str,
        expected: Option<&str>,
        actor: &Actor,
    ) -> Result<(bool, String), VaultError> {
        self.writable(id)?;
        let _guard = self.lock.lock().await;
        let path = self.note_path(id).await?;
        let existing = match tokio::fs::read(&path).await {
            Ok(raw) => Some(raw),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        if let Some(expected) = expected {
            check_hash(existing.as_deref(), expected)?;
        }
        let had_bom = existing
            .as_deref()
            .map(|raw| raw.starts_with("\u{feff}".as_bytes()));
        let created = !exists(&path).await?;
        let content = keep_bom(had_bom, content.to_string());
        write_atomic(&path, content.as_bytes()).await?;
        self.index.note_changed(&path);
        self.record(id, existing.as_deref(), &content, actor);
        Ok((created, content))
    }

    /// Sets and removes top-level frontmatter keys of an existing note whose file still has the
    /// hash `expected`, through `patch_note_file` alone (PRD-052 § 1): the body and the untouched
    /// keys keep their bytes. Never `save_note`'s fallback that writes the block anew: a block it
    /// cannot patch in place is `400 frontmatter-style`, nothing written. Returns the text.
    pub async fn patch_frontmatter(
        &self,
        id: &str,
        set: &Map<String, Value>,
        unset: &[String],
        expected: &str,
        actor: &Actor,
    ) -> Result<String, VaultError> {
        self.writable(id)?;
        let _guard = self.lock.lock().await;
        let path = self.note_path(id).await?;
        let raw = match tokio::fs::read(&path).await {
            Ok(raw) => Some(raw),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        check_hash(raw.as_deref(), expected)?;
        let raw = String::from_utf8(raw.unwrap_or_default())
            .map_err(|_| invalid("The note is not UTF-8 text"))?;
        let patched = patch_text(&raw, set, unset)?;
        if patched != raw {
            write_atomic(&path, patched.as_bytes()).await?;
            self.index.note_changed(&path);
            self.record(id, Some(raw.as_bytes()), &patched, actor);
        }
        Ok(patched)
    }

    /// Appends `line` to the body of note `id` (created with a `# Tasks` heading when missing)
    /// under one vault lock, the frontmatter kept as `save_note` keeps it. Returns whether the
    /// note was created and the body written.
    pub async fn append_task(
        &self,
        id: &str,
        line: &str,
        actor: &Actor,
    ) -> Result<(bool, String), VaultError> {
        self.writable(id)?;
        let _guard = self.lock.lock().await;
        let path = self.note_path(id).await?;
        let body = match tokio::fs::read_to_string(&path).await {
            Ok(raw) => match parse_note(&raw) {
                Ok(note) => format!("{}\n{line}\n", note.content.trim_end()),
                // A frontmatter the parser refuses is never dropped by a task.
                Err(_) => {
                    return Err(invalid(
                        "The note's frontmatter cannot be kept: fix it first",
                    ))
                }
            },
            Err(e) if e.kind() == ErrorKind::NotFound => format!("# Tasks\n\n{line}\n"),
            Err(e) => return Err(e.into()),
        };
        let save = Save {
            body: &body,
            frontmatter: None,
            frontmatter_text: None,
            expected_hash: None,
            create_only: false,
        };
        let (created, _) = self.save_locked(id, save, actor).await?;
        Ok((created, body))
    }

    /// Body + frontmatter into one file, checked and written under the vault lock.
    /// Returns whether the note was created and the file written.
    pub async fn save_note(
        &self,
        id: &str,
        save: Save<'_>,
        actor: &Actor,
    ) -> Result<(bool, String), VaultError> {
        self.writable(id)?;
        let _guard = self.lock.lock().await;
        self.save_locked(id, save, actor).await
    }

    /// `save_note` for a caller that holds the vault lock.
    async fn save_locked(
        &self,
        id: &str,
        save: Save<'_>,
        actor: &Actor,
    ) -> Result<(bool, String), VaultError> {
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
        let had_bom = existing.as_deref().map(|raw| raw.starts_with('\u{feff}'));
        if let Some(text) = save.frontmatter_text {
            let raw = keep_bom(had_bom, typed_note_file(text, save.body)?);
            write_atomic(&path, raw.as_bytes()).await?;
            self.index.note_changed(&path);
            self.record(id, existing.as_deref().map(str::as_bytes), &raw, actor);
            return Ok((existing.is_none(), raw));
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
        let raw = keep_bom(had_bom, raw);
        write_atomic(&path, raw.as_bytes()).await?;
        self.index.note_changed(&path);
        self.record(id, existing.as_deref().map(str::as_bytes), &raw, actor);
        Ok((existing.is_none(), raw))
    }

    /// Returns whether a file was removed (a missing note is not an error).
    /// Kept in the trash first, unless `permanent`.
    pub async fn delete_note(
        &self,
        id: &str,
        actor: &Actor,
        permanent: bool,
    ) -> Result<bool, VaultError> {
        self.writable(id)?;
        let _guard = self.lock.lock().await;
        let path = self.note_path(id).await?;
        // A symlink loses no data when it goes; a missing note is no entry.
        if tokio::fs::symlink_metadata(&path)
            .await
            .is_ok_and(|meta| meta.is_file())
        {
            let kept = self.indexed(&path).await.0;
            let files = vec![(kept.clone(), "note")];
            self.to_trash(("note", kept), files, (actor, None), permanent)
                .await?;
        }
        let removed = match tokio::fs::remove_file(&path).await {
            Ok(()) => true,
            Err(e) if e.kind() == ErrorKind::NotFound => false,
            Err(e) => return Err(e.into()),
        };
        // Marked after the change: a list racing it must not consume the mark early.
        self.index.note_changed(&path);
        if let (true, Some(history)) = (removed, &self.history) {
            history.deleted(format!("{}.md", id.trim()), false);
        }
        Ok(removed)
    }

    /// Returns the new id as the index names it (`indexed`), and the links it rewrote.
    pub async fn rename_note(
        &self,
        id: &str,
        new_id: &str,
        actor: &Actor,
    ) -> Result<(String, Relinked), VaultError> {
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
        let started = Instant::now();
        let held = self.lock.clone().lock_owned().await;
        let from = self.note_path(old).await?;
        let to = self.note_path(new).await?;
        let (real, same) = self.check_move(&from, &to, false).await?;
        let relinked = self
            .relocate(
                held,
                (&from, &to, same),
                (real.clone(), started),
                (Kind::Note, actor),
            )
            .await?;
        // The index knows the path in its case on disk.
        let (id, landed) = self.indexed(&to).await;
        self.index.note_changed(&real);
        self.index.note_changed(&landed);
        Ok((id.strip_suffix(".md").unwrap_or(&id).to_string(), relinked))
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

    /// Returns the new path as the index names it (`indexed`), and the links it rewrote.
    pub async fn rename_folder(
        &self,
        folder: &str,
        new_folder: &str,
        actor: &Actor,
    ) -> Result<(String, Relinked), VaultError> {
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
        let started = Instant::now();
        let held = self.lock.clone().lock_owned().await;
        let from = self.folder_path(old).await?;
        let to = self.folder_path(new).await?;
        let (real, same) = self.check_move(&from, &to, true).await?;
        let (source, cap) = (from.clone(), self.moves.cap);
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
        let relinked = self
            .relocate(
                held,
                (&from, &to, same),
                (real, started),
                (Kind::Folder, actor),
            )
            .await?;
        self.index.tree_changed();
        Ok((self.indexed(&to).await.0, relinked))
    }

    /// Without `recursive`, only a folder holding nothing but its marker is removed.
    /// A recursive delete's files are kept in the trash first, unless `permanent`.
    pub async fn delete_folder(
        &self,
        folder: &str,
        recursive: bool,
        actor: &Actor,
        permanent: bool,
    ) -> Result<(), VaultError> {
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
            if !permanent {
                let (kept, real) = self.indexed(&dir).await;
                let root = self.root.clone();
                let files = tokio::task::spawn_blocking(move || trash_files(&root, &real))
                    .await
                    .map_err(std::io::Error::other)??;
                self.to_trash(("folder", kept), files, (actor, None), false)
                    .await?;
            }
            tokio::fs::remove_dir_all(&dir).await?;
            self.index.tree_changed();
            if let Some(history) = &self.history {
                history.deleted(folder.trim().trim_matches('/').to_string(), true);
            }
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

/// A file the sync engine sees (ADR-031 § 2.5): vault-relative path, size, modification time
/// (nanoseconds since the epoch: a cheap "unchanged" check against `sync_state`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncFile {
    pub path: String,
    pub size: u64,
    pub mtime: i64,
}

/// Never synced, either way (ADR-031 § 2.5): a dot segment (`.git`, the core's temps and
/// journals, an AppleDouble `._x`, other tools' hidden folders) or file-manager junk.
pub fn sync_excluded(rel: &str) -> bool {
    rel.split('/').any(|segment| segment.starts_with('.'))
        || rel
            .rsplit('/')
            .next()
            .is_some_and(|name| OS_JUNK.contains(&name))
}

fn mtime_of(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos().min(i64::MAX as u128) as i64)
}

/// The sync's walk of the whole vault: regular files only, symlinks never followed nor listed,
/// exclusions skipped. Any unreadable folder fails the walk: a partial listing would read as
/// local deletes.
fn walk_sync(root: &Path) -> std::io::Result<Vec<SyncFile>> {
    let (mut files, mut stack) = (Vec::new(), vec![root.to_path_buf()]);
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                eprintln!(
                    "fluffmind: sync skips {} (its name is not UTF-8)",
                    entry.path().display()
                );
                continue;
            };
            if sync_excluded(&name) {
                continue;
            }
            let kind = entry.file_type()?;
            if kind.is_dir() {
                stack.push(entry.path());
            } else if kind.is_file() {
                let meta = entry.metadata()?;
                files.push(SyncFile {
                    path: relative(root, &entry.path()),
                    size: meta.len(),
                    mtime: mtime_of(&meta),
                });
            }
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

/// The sync write path (ADR-031 § 2.6): pulled files, and remote deletes applied here. Separate
/// from the note and attachment writes: **content roots do not apply**, every file type goes,
/// but the path stays inside the root, never through a symlink (file or folder), never on a
/// dot segment or the exclusions. The caller holds the vault lock (`held`), so a move job
/// (ADR-028) is never interleaved; it records the new state before releasing it.
impl Vault {
    /// The `sync_state` key of `path`: NFC, and case-folded where the file system folds case.
    pub fn sync_key(&self, path: &str) -> String {
        let nfc: String = path.nfc().collect();
        match self.folds_case {
            true => nfc.to_lowercase(),
            false => nfc,
        }
    }

    /// Every file the sync covers (ADR-031 § 2.5), sorted by path.
    pub async fn sync_files(&self) -> Result<Vec<SyncFile>, VaultError> {
        let root = self.root.clone();
        Ok(tokio::task::spawn_blocking(move || walk_sync(&root))
            .await
            .map_err(std::io::Error::other)??)
    }

    fn sync_path(&self, rel: &str) -> Result<PathBuf, VaultError> {
        let path = join_relative(&self.root, rel, "Path")?;
        if sync_excluded(rel.trim()) {
            return Err(refused(
                400,
                "hidden",
                "Hidden files, folders and file-manager files are never synced",
            ));
        }
        Ok(path)
    }

    /// The SHA-256 of a synced file, streamed (any size). `None` only when it is gone: any other
    /// failure (no permission, an I/O error, a symlink or folder swapped in) is an error, never
    /// read as a delete.
    pub async fn sync_hash(&self, rel: &str) -> Result<Option<(String, SyncFile)>, VaultError> {
        use sha2::Digest;
        let path = self.sync_path(rel)?;
        let rel = rel.trim().to_string();
        Ok(tokio::task::spawn_blocking(move || {
            use std::io::Read;
            let Some((mut file, meta)) = sync_open(&path)? else {
                return Ok(None);
            };
            let mut hasher = sha2::Sha256::new();
            let mut buf = vec![0; 64 * 1024];
            loop {
                match file.read(&mut buf)? {
                    0 => break,
                    n => hasher.update(&buf[..n]),
                }
            }
            let file = SyncFile {
                path: rel,
                size: meta.len(),
                mtime: mtime_of(&meta),
            };
            Ok::<_, std::io::Error>(Some((format!("{:x}", hasher.finalize()), file)))
        })
        .await
        .map_err(std::io::Error::other)??)
    }

    /// The bytes of a synced file of at most `cap` bytes (`413 too-large` above). `None` only
    /// when it is gone, as `sync_hash`.
    pub async fn sync_read(
        &self,
        rel: &str,
        cap: u64,
    ) -> Result<Option<(Vec<u8>, SyncFile)>, VaultError> {
        let path = self.sync_path(rel)?;
        let rel = rel.trim().to_string();
        let read = tokio::task::spawn_blocking(move || {
            use std::io::Read;
            let Some((file, meta)) = sync_open(&path)? else {
                return Ok(None);
            };
            let mut bytes = Vec::new();
            file.take(cap + 1).read_to_end(&mut bytes)?;
            let file = SyncFile {
                path: rel,
                size: meta.len(),
                mtime: mtime_of(&meta),
            };
            Ok::<_, std::io::Error>(Some((bytes, file)))
        })
        .await
        .map_err(std::io::Error::other)??;
        match read {
            Some((bytes, _)) if bytes.len() as u64 > cap => Err(refused(
                413,
                "too-large",
                "The file is over the sync size limit",
            )),
            read => Ok(read),
        }
    }

    /// Something (anything) is at `rel`: a conflict copy's name is taken.
    pub async fn sync_exists(&self, rel: &str) -> bool {
        match self.sync_path(rel) {
            Ok(path) => tokio::fs::symlink_metadata(path).await.is_ok(),
            Err(_) => true,
        }
    }

    /// The target is no symlink nor folder, and its deepest existing folder resolves to itself.
    async fn sync_target(&self, path: &Path) -> Result<bool, VaultError> {
        let symlink = || {
            refused(
                409,
                "symlink",
                "A symlink or a symlinked folder is never synced",
            )
        };
        let present = match tokio::fs::symlink_metadata(path).await {
            Ok(meta) if meta.is_symlink() => return Err(symlink()),
            Ok(meta) if meta.is_dir() => return Err(taken()),
            Ok(_) => true,
            Err(e) if e.kind() == ErrorKind::NotFound => false,
            Err(e) => return Err(e.into()),
        };
        if !self.real_ancestor(path).await? {
            return Err(symlink());
        }
        Ok(present)
    }

    /// Writes a pulled file atomically (`fsio`), creating its folders; returns what is on disk
    /// now. `held` is the vault lock, `target` the sync target it came from.
    pub async fn sync_write(
        &self,
        _held: &OwnedMutexGuard<()>,
        rel: &str,
        bytes: &[u8],
        target: &str,
    ) -> Result<SyncFile, VaultError> {
        let path = self.sync_path(rel)?;
        self.sync_target(&path).await?;
        let path = self.contained(path).await?;
        let new_folder = match path.parent() {
            Some(parent) => !exists(parent).await?,
            None => false,
        };
        // Versions are of notes only.
        let note = self
            .history
            .as_ref()
            .filter(|_| rel.trim().ends_with(".md"));
        let old = match note {
            Some(_) => tokio::fs::read(&path).await.ok(),
            None => None,
        };
        write_atomic(&path, bytes).await?;
        if new_folder {
            self.index.tree_changed();
        }
        self.index.note_changed(&path);
        if let Some(history) = note {
            let rel = rel.trim().to_string();
            history.written(rel, old.as_deref(), bytes, &Actor::INSTANCE, Some(target));
        }
        let meta = tokio::fs::symlink_metadata(&path).await?;
        Ok(SyncFile {
            path: rel.trim().to_string(),
            size: meta.len(),
            mtime: mtime_of(&meta),
        })
    }

    /// Removes a synced file deleted on the remote; `false` when it was already gone. A symlink
    /// or a folder is never removed. Kept in the trash first. `held` is the vault lock, `target`
    /// the sync target whose delete this is.
    pub async fn sync_delete(
        &self,
        _held: &OwnedMutexGuard<()>,
        rel: &str,
        target: &str,
    ) -> Result<bool, VaultError> {
        let path = self.sync_path(rel)?;
        if !self.sync_target(&path).await? {
            return Ok(false);
        }
        let path = self.contained(path).await?;
        let kept = rel.trim().to_string();
        let kind = trash_kind(&kept);
        let files = vec![(kept.clone(), kind)];
        self.to_trash((kind, kept), files, (&Actor::INSTANCE, Some(target)), false)
            .await?;
        tokio::fs::remove_file(&path).await?;
        self.index.note_changed(&path);
        if let Some(history) = &self.history {
            history.deleted(rel.trim().to_string(), false);
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_sync_write_path_keeps_its_guards_but_not_the_content_roots() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.join("notes")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(outside.path(), root.join("linked")).unwrap();
        let options = MoveOptions {
            folds_case: Some(false),
            ..MoveOptions::default()
        };
        let vault = Vault::open(&root, vec!["notes".into()], options, None).unwrap();
        let held = vault.write_lock().lock_owned().await;
        // Outside the content roots, any file type.
        let file = vault
            .sync_write(&held, "board/plan.canvas", b"{}", "t")
            .await
            .unwrap();
        assert_eq!((file.path.as_str(), file.size), ("board/plan.canvas", 2));
        assert_eq!(
            std::fs::read_to_string(root.join("board/plan.canvas")).unwrap(),
            "{}"
        );
        for bad in [
            "../x.md",
            ".git/config",
            "a/.hidden.md",
            "/abs.md",
            ".DS_Store",
        ] {
            assert!(
                vault.sync_write(&held, bad, b"x", "t").await.is_err(),
                "{bad}"
            );
        }
        #[cfg(unix)]
        {
            let error = vault
                .sync_write(&held, "linked/a.md", b"x", "t")
                .await
                .unwrap_err();
            assert!(
                matches!(error, VaultError::Refused(409, "symlink", _)),
                "{error:?}"
            );
            assert!(!outside.path().join("a.md").exists());
            std::os::unix::fs::symlink(root.join("board/plan.canvas"), root.join("l.md")).unwrap();
            assert!(vault.sync_delete(&held, "l.md", "t").await.is_err());
            assert!(root.join("board/plan.canvas").exists());
        }
        // The walk lists it, skips the exclusions and never follows a symlink.
        std::fs::write(root.join(".fluffmind-1-1.tmp"), "t").unwrap();
        std::fs::write(root.join("notes/Thumbs.db"), "t").unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::write(root.join(".git/HEAD"), "t").unwrap();
        let paths: Vec<String> = vault
            .sync_files()
            .await
            .unwrap()
            .into_iter()
            .map(|f| f.path)
            .collect();
        assert_eq!(paths, ["board/plan.canvas"]);
        assert!(vault
            .sync_delete(&held, "board/plan.canvas", "t")
            .await
            .unwrap());
        assert!(!vault
            .sync_delete(&held, "board/plan.canvas", "t")
            .await
            .unwrap());
    }

    #[tokio::test]
    async fn a_note_changed_between_plan_and_swap_is_left_and_listed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for (rel, text) in [
            ("old/n.md", "# N\n"),
            ("a.md", "[[old/n]]\n"),
            ("b.md", "[[old/n]] b\n"),
        ] {
            std::fs::create_dir_all(root.join(rel).parent().unwrap()).unwrap();
            std::fs::write(root.join(rel), text).unwrap();
        }
        let options = MoveOptions {
            folds_case: Some(false),
            ..MoveOptions::default()
        };
        let vault = Vault::open(&root, Vec::new(), options, None).unwrap();
        EDITS_BEFORE_SWAP
            .lock()
            .unwrap()
            .push((root.join("a.md"), "edited meanwhile\n"));
        let (id, links) = vault
            .rename_note("old/n", "new/n", &Actor::INSTANCE)
            .await
            .unwrap();
        assert_eq!(id, "new/n");
        assert_eq!((links.notes, links.links), (vec!["b".to_string()], 1));
        assert_eq!(links.skipped, [("a".to_string(), "changed")]);
        assert_eq!(
            std::fs::read_to_string(root.join("a.md")).unwrap(),
            "edited meanwhile\n"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("b.md")).unwrap(),
            "[[new/n]] b\n"
        );
        let left: Vec<_> = std::fs::read_dir(&root)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with(".fluffmind-"))
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }

    #[tokio::test]
    async fn a_raw_write_keeps_the_files_bom_and_never_adds_one() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let vault = Vault::open(&root, Vec::new(), MoveOptions::default(), None).unwrap();
        let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap();
        std::fs::write(root.join("bom.md"), "\u{feff}---\r\na: 1\r\n---\r\nOld\r\n").unwrap();
        std::fs::write(root.join("plain.md"), "Old\n").unwrap();
        vault
            .write_note(
                "bom",
                "---\r\na: 2\r\n---\r\nNew\r\n",
                None,
                &Actor::INSTANCE,
            )
            .await
            .unwrap();
        assert_eq!(read("bom.md"), "\u{feff}---\r\na: 2\r\n---\r\nNew\r\n");
        vault
            .write_note("plain", "\u{feff}New\n", None, &Actor::INSTANCE)
            .await
            .unwrap();
        assert_eq!(read("plain.md"), "New\n");
        // A new file is written as given.
        vault
            .write_note("new", "\u{feff}New\n", None, &Actor::INSTANCE)
            .await
            .unwrap();
        assert_eq!(read("new.md"), "\u{feff}New\n");
    }

    #[tokio::test]
    async fn a_query_stops_at_its_byte_budget() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for name in ["a", "b", "c"] {
            std::fs::write(root.join(format!("{name}.md")), "# Note of ten\n").unwrap();
        }
        let vault = Vault::open(&root, Vec::new(), MoveOptions::default(), None).unwrap();
        let ids = |rows: &[(NoteSummary, String)]| -> Vec<String> {
            rows.iter().map(|(n, _)| n.id.clone()).collect()
        };
        // Two files (14 bytes each) reach 20 bytes: the third is not read.
        let (rows, truncated) = vault.query_notes("", None, 1000, 20).await.unwrap();
        assert_eq!(
            (ids(&rows), truncated),
            (vec!["a".into(), "b".into()], true)
        );
        let (rows, truncated) = vault.query_notes("", None, 1000, 1 << 20).await.unwrap();
        assert_eq!((rows.len(), truncated), (3, false));
    }

    #[tokio::test]
    async fn an_agent_hash_of_a_non_utf8_note_is_the_hash_its_read_answered() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::write(root.join("latin.md"), b"# Caf\xe9\n").unwrap();
        let vault = Vault::open(&root, Vec::new(), MoveOptions::default(), None).unwrap();
        let read = vault.read_note("latin").await.unwrap();
        assert_eq!(read.content_hash, content_hash("# Caf\u{fffd}\n"));
        vault
            .write_note(
                "latin",
                "# Café\n",
                Some(&read.content_hash),
                &Actor::INSTANCE,
            )
            .await
            .unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("latin.md")).unwrap(),
            "# Café\n"
        );
    }
}
