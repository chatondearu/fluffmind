//! Note and folder files under one vault root (PLAN-043 R1). No Git on any path here:
//! snapshots are a separate, opt-in module (R3).
//!
//! Every mutation holds the vault's mutex, so two writes to one vault never interleave
//! (the Node server keeps its own workspace lock in front of this one).

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use tokio::sync::{Mutex, OwnedMutexGuard};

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

#[derive(Debug)]
pub enum VaultError {
    Invalid(String),
    NotFound(String),
    Conflict(String),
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

pub struct Vault {
    /// Canonical root: symlink checks compare canonical paths against it.
    root: PathBuf,
    /// Shared with the vault's snapshot, so a commit never interleaves with a write.
    lock: Arc<Mutex<()>>,
    index: Arc<Index>,
    /// ADR-012: no note or folder is written outside them; empty = the whole vault.
    content_roots: Vec<String>,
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

impl Vault {
    /// Starts the vault's file watcher; the index itself is built on first use.
    pub fn open(path: &Path, content_roots: Vec<String>) -> Result<Self, String> {
        let root =
            std::fs::canonicalize(path).map_err(|e| format!("Vault {}: {e}", path.display()))?;
        if !root.is_dir() {
            return Err(format!("Vault {} is not a directory", path.display()));
        }
        Ok(Self {
            index: Arc::new(Index::open(root.clone(), content_roots.clone())),
            root,
            lock: Arc::default(),
            content_roots,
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

    pub async fn rename_note(&self, id: &str, new_id: &str) -> Result<(), VaultError> {
        if new_id.trim().is_empty() || new_id.trim() == id.trim() {
            return Err(invalid("New note id is required"));
        }
        self.writable(id)?;
        self.writable(new_id)?;
        let _guard = self.lock.lock().await;
        let from = self.note_path(id).await?;
        let to = self.note_path(new_id).await?;
        if !exists(&from).await? {
            return Err(VaultError::NotFound("Note not found".into()));
        }
        if exists(&to).await? {
            return Err(VaultError::Conflict("Target note already exists".into()));
        }
        if let Some(dir) = to.parent() {
            tokio::fs::create_dir_all(dir).await?;
        }
        tokio::fs::rename(&from, &to).await?;
        self.index.note_changed(&from);
        self.index.note_changed(&to);
        Ok(())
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

    pub async fn rename_folder(&self, folder: &str, new_folder: &str) -> Result<(), VaultError> {
        let (old, new) = (folder.trim(), new_folder.trim());
        if old == new {
            return Err(invalid("Folder path unchanged"));
        }
        if new.starts_with(&format!("{old}/")) {
            return Err(invalid("A folder cannot move into itself"));
        }
        self.writable(old)?;
        self.writable(new)?;
        let _guard = self.lock.lock().await;
        let from = self.folder_path(old).await?;
        let to = self.folder_path(new).await?;
        if !tokio::fs::metadata(&from).await.is_ok_and(|m| m.is_dir()) {
            return Err(VaultError::NotFound("Folder not found".into()));
        }
        if exists(&to).await? {
            return Err(VaultError::Conflict("Target folder already exists".into()));
        }
        if let Some(dir) = to.parent() {
            tokio::fs::create_dir_all(dir).await?;
        }
        tokio::fs::rename(&from, &to).await?;
        self.index.tree_changed();
        Ok(())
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
            // Does not follow symlinks: a link to outside is unlinked, not emptied.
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
