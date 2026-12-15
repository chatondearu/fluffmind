//! One writer per vault (ADR-034 § 5, card agents-1-single-writer).
//!
//! - **One process per vault folder on a machine.** `serve` and `fluffmind mcp` take an
//!   exclusive advisory lock (`flock` / `LockFileEx`) on `<state dir>/fluffmind/locks/<key>.lock`
//!   while a vault is open; `key` is the SHA-256 of the vault root's canonical path, case-folded
//!   where its file system folds case. Keyed on the folder, never on a vault id or a data dir, so
//!   the same folder opened by id and by path, through a symlink, in another case, or from two
//!   data dirs, is one lock. The holder writes what it is into the file (`serve`: its URL) for the
//!   process it refuses. Limit: another OS user, or a container on a shared volume, has another
//!   state dir and is not excluded.
//! - **One instance per Git branch, claimed by an owner.** A GitHub or Git `sync` vault may keep
//!   `MARKER` (`instance`, a random id per data dir; `label`, the host name; `since`) in its
//!   repository. Fluffmind writes it only on an owner's "Claim writer"
//!   (`Snapshotter::claim`); a fetch finding another instance in it stops this one's pushes
//!   (`foreign-writer`). No marker: every instance pushes, as before.

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::fsio::{create_private_dir, PRIVATE_FILE};

/// Where this process locks vault folders, and what it tells a process it refuses.
#[derive(Clone, Debug)]
pub struct FolderLocks {
    pub dir: PathBuf,
    /// One line: the URL of a `serve` (the refused `mcp` points at its `/api/mcp`), else what
    /// the holder is.
    pub holder: String,
}

/// The user's state dir: `$XDG_STATE_HOME` when set, else `~/Library/Application Support`
/// (macOS), `%LOCALAPPDATA%` (Windows) or `~/.local/state`.
pub fn state_dir() -> Option<PathBuf> {
    let absolute = |v: std::ffi::OsString| Some(PathBuf::from(v)).filter(|p| p.is_absolute());
    if let Some(dir) = std::env::var_os("XDG_STATE_HOME").and_then(absolute) {
        return Some(dir);
    }
    if cfg!(windows) {
        return std::env::var_os("LOCALAPPDATA").and_then(absolute);
    }
    let home = std::env::var_os("HOME").and_then(absolute)?;
    Some(match cfg!(target_os = "macos") {
        true => home.join("Library/Application Support"),
        false => home.join(".local/state"),
    })
}

/// Held while a vault is open (`Vault`); the OS lock goes with the last handle.
#[derive(Debug)]
pub struct FolderLock {
    _file: File,
}

/// The folder locks this process holds, by key: a vault opened again here (an entry edit, two
/// ids on one folder) shares its lock instead of refusing itself.
static HELD: Mutex<BTreeMap<String, Weak<FolderLock>>> = Mutex::new(BTreeMap::new());

/// The lock key of a canonical vault root (`vault::fold_path`).
pub fn key(root: &Path, folds_case: bool) -> String {
    let path = crate::vault::fold_path(folds_case, &root.to_string_lossy());
    format!("{:x}", Sha256::digest(path.as_bytes()))
}

impl FolderLocks {
    /// `<state dir>/fluffmind/locks`; `None` without a state dir.
    pub fn new(holder: String) -> Option<Self> {
        state_dir().map(|dir| Self {
            dir: dir.join("fluffmind").join("locks"),
            holder,
        })
    }

    /// Locks the canonical `root` for this process. `Err` when another process holds it. A lock
    /// file that cannot be made (a read-only home) only warns: the vault opens unlocked.
    pub fn acquire(
        &self,
        root: &Path,
        folds_case: bool,
    ) -> Result<Option<Arc<FolderLock>>, String> {
        let key = key(root, folds_case);
        let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(lock) = held.get(&key).and_then(Weak::upgrade) {
            return Ok(Some(lock));
        }
        let path = self.dir.join(format!("{key}.lock"));
        let unlocked = |e: &dyn std::fmt::Display| {
            eprintln!(
                "fluffmind: WARNING: vault {} is not locked ({}: {e}): another process could write it too",
                root.display(),
                path.display()
            );
            Ok(None)
        };
        let file = match open_lock_file(&self.dir, &path) {
            Ok(file) => file,
            Err(e) => return unlocked(&e),
        };
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(refusal(root, &path)),
            Err(TryLockError::Error(e)) => return unlocked(&e),
        }
        // Opened without truncating: a refused process must never clear the holder's line.
        let _ = file
            .set_len(0)
            .and_then(|()| (&file).write_all(self.holder.as_bytes()));
        let lock = Arc::new(FolderLock { _file: file });
        held.retain(|_, weak| weak.strong_count() > 0);
        held.insert(key, Arc::downgrade(&lock));
        Ok(Some(lock))
    }
}

fn open_lock_file(dir: &Path, path: &Path) -> std::io::Result<File> {
    create_private_dir(dir)?;
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, PRIVATE_FILE);
    options.open(path)
}

/// "Fluffmind is running on this vault", with the holder's `/api/mcp` when it wrote its URL.
/// Read as data: one line, no control characters (on Windows the locked file reads as empty).
fn refusal(root: &Path, lock: &Path) -> String {
    let text = std::fs::read_to_string(lock).unwrap_or_default();
    let holder: String = text
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect();
    let how = match holder.as_str() {
        h if h.starts_with("http://") || h.starts_with("https://") => {
            format!("use `{}/api/mcp`", h.trim_end_matches('/'))
        }
        "" => "stop it first".to_string(),
        h => format!("{h} holds it"),
    };
    format!(
        "Fluffmind is running on this vault ({}): {how}",
        root.display()
    )
}

/// The writer marker, at the vault root (ADR-034 § 5).
pub const MARKER: &str = ".fluffmind/writer.toml";

/// `MARKER`'s fields: which instance pushes the branch, its host name and since when.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marker {
    pub instance: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub since: String,
}

impl Marker {
    /// `None` for a marker that does not read (or names no instance): its branch then has a
    /// writer nobody can match (fail closed).
    pub fn parse(text: &str) -> Option<Self> {
        toml::from_str::<Self>(text)
            .ok()
            .filter(|m| !m.instance.trim().is_empty())
    }

    pub fn render(&self) -> String {
        format!(
            "# Written by Fluffmind's \"Claim writer\": only this instance pushes the branch.\n{}",
            toml::to_string(self).expect("plain strings")
        )
    }
}

/// Writes `marker` into `root`'s `MARKER`, never through a symlinked `.fluffmind`.
pub async fn write_marker(root: &Path, marker: &Marker) -> std::io::Result<()> {
    let dir = root.join(".fluffmind");
    match tokio::fs::symlink_metadata(&dir).await {
        Ok(meta) if !meta.is_dir() => {
            return Err(std::io::Error::other(
                ".fluffmind is not a folder (a symlink?): the writer marker is not written",
            ))
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => tokio::fs::create_dir(&dir).await?,
        Err(e) => return Err(e),
    }
    // A rename replaces a symlink at the file's name itself, never what it points at.
    crate::fsio::write_atomic(&root.join(MARKER), marker.render().as_bytes()).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn locks(dir: &Path, holder: &str) -> FolderLocks {
        FolderLocks {
            dir: dir.join("locks"),
            holder: holder.into(),
        }
    }

    #[test]
    fn a_folder_held_elsewhere_is_refused_and_one_held_here_is_shared() {
        let state = tempfile::tempdir().unwrap();
        let vault = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(vault.path()).unwrap();
        let ours = locks(state.path(), "http://127.0.0.1:8788");
        let first = ours.acquire(&root, false).unwrap().unwrap();
        // The same process opening the folder again (an entry edit) shares the lock.
        let again = ours.acquire(&root, false).unwrap().unwrap();
        assert!(Arc::ptr_eq(&first, &again));
        let path = ours.dir.join(format!("{}.lock", key(&root, false)));
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "http://127.0.0.1:8788"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&ours.dir), 0o700);
            assert_eq!(mode(&path), 0o600);
        }
        drop((first, again));

        // Another process holds it: a handle outside `HELD` (flock is per open file).
        let other = File::options().read(true).write(true).open(&path).unwrap();
        other.lock().unwrap();
        (&other).write_all(b"http://127.0.0.1:9000/\n").unwrap();
        let refused = ours.acquire(&root, false).unwrap_err();
        assert!(
            refused.starts_with("Fluffmind is running on this vault")
                && refused.ends_with("use `http://127.0.0.1:9000/api/mcp`"),
            "{refused}"
        );
        drop(other);
        assert!(ours.acquire(&root, false).unwrap().is_some());
    }

    #[test]
    fn the_key_folds_case_only_where_the_file_system_does() {
        let (a, b) = (Path::new("/v/Notes"), Path::new("/v/notes"));
        assert_ne!(key(a, false), key(b, false));
        assert_eq!(key(a, true), key(b, true));
        // APFS takes NFC and NFD for one name.
        assert_eq!(
            key(Path::new("/v/caf\u{e9}"), true),
            key(Path::new("/v/cafe\u{301}"), true)
        );
    }

    #[test]
    fn an_unreadable_marker_names_no_instance() {
        let marker = Marker {
            instance: "abc".into(),
            label: "laptop \"one\"".into(),
            since: "2026-12-15T10:00:00.000Z".into(),
        };
        assert_eq!(Marker::parse(&marker.render()), Some(marker));
        for bad in ["", "instance = \"\"", "label = \"x\"", "not toml ="] {
            assert_eq!(Marker::parse(bad), None, "{bad}");
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn the_marker_is_never_written_through_a_symlink() {
        let vault = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let marker = Marker {
            instance: "abc".into(),
            label: String::new(),
            since: String::new(),
        };
        std::os::unix::fs::symlink(outside.path(), vault.path().join(".fluffmind")).unwrap();
        assert!(write_marker(vault.path(), &marker).await.is_err());
        assert!(!outside.path().join("writer.toml").exists());

        std::fs::remove_file(vault.path().join(".fluffmind")).unwrap();
        std::fs::create_dir(vault.path().join(".fluffmind")).unwrap();
        let target = outside.path().join("target");
        std::os::unix::fs::symlink(&target, vault.path().join(MARKER)).unwrap();
        write_marker(vault.path(), &marker).await.unwrap();
        assert!(!target.exists(), "the link itself is replaced");
        let written = std::fs::read_to_string(vault.path().join(MARKER)).unwrap();
        assert_eq!(Marker::parse(&written), Some(marker));
    }
}
