//! Note and folder files under one vault root (PLAN-043 R1). No Git on any path here:
//! snapshots are a separate, opt-in module (R3).
//!
//! Every mutation holds the vault's mutex, so two writes to one vault never interleave
//! (the Node server keeps its own workspace lock in front of this one).

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use tokio::sync::Mutex;

use crate::fsio::write_atomic;

/// Marks an explicit (possibly empty) folder; same name as the Node server's.
pub const FOLDER_MARKER: &str = ".fluffmind-folder";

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
    lock: Mutex<()>,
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

async fn exists(path: &Path) -> Result<bool, VaultError> {
    // symlink_metadata: a dangling symlink still occupies the name.
    match tokio::fs::symlink_metadata(path).await {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

impl Vault {
    pub fn open(path: &Path) -> Result<Self, String> {
        let root =
            std::fs::canonicalize(path).map_err(|e| format!("Vault {}: {e}", path.display()))?;
        if !root.is_dir() {
            return Err(format!("Vault {} is not a directory", path.display()));
        }
        Ok(Self {
            root,
            lock: Mutex::new(()),
        })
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

    pub async fn read_note(&self, id: &str) -> Result<String, VaultError> {
        let path = self.note_path(id).await?;
        match tokio::fs::read_to_string(&path).await {
            Ok(content) => Ok(content),
            Err(e) if e.kind() == ErrorKind::NotFound => {
                Err(VaultError::NotFound("Note not found".into()))
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Returns whether the note was created.
    pub async fn write_note(&self, id: &str, content: &str) -> Result<bool, VaultError> {
        let _guard = self.lock.lock().await;
        let path = self.note_path(id).await?;
        let created = !exists(&path).await?;
        write_atomic(&path, content.as_bytes()).await?;
        Ok(created)
    }

    /// Returns whether a file was removed (a missing note is not an error).
    pub async fn delete_note(&self, id: &str) -> Result<bool, VaultError> {
        let _guard = self.lock.lock().await;
        let path = self.note_path(id).await?;
        match tokio::fs::remove_file(&path).await {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    pub async fn rename_note(&self, id: &str, new_id: &str) -> Result<(), VaultError> {
        if new_id.trim().is_empty() || new_id.trim() == id.trim() {
            return Err(invalid("New note id is required"));
        }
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
        Ok(())
    }

    pub async fn create_folder(&self, folder: &str) -> Result<(), VaultError> {
        let _guard = self.lock.lock().await;
        let dir = self.folder_path(folder).await?;
        tokio::fs::create_dir_all(&dir).await?;
        tokio::fs::write(dir.join(FOLDER_MARKER), "{}\n").await?;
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
        Ok(())
    }

    /// Without `recursive`, only a folder holding nothing but its marker is removed.
    pub async fn delete_folder(&self, folder: &str, recursive: bool) -> Result<(), VaultError> {
        let _guard = self.lock.lock().await;
        let dir = self.folder_path(folder).await?;
        if !exists(&dir).await? {
            return Err(VaultError::NotFound("Folder not found".into()));
        }
        if recursive {
            // Does not follow symlinks: a link to outside is unlinked, not emptied.
            tokio::fs::remove_dir_all(&dir).await?;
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
        Ok(())
    }
}
