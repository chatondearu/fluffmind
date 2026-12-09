//! Atomic file replacement, copied from `fluffmind-daemon` (frozen, PLAN-043 R1).
//! The Nuxt app may read the same vault concurrently: never expose a half-written file,
//! so write a temp file in the same directory and rename it over.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Distinguishes concurrent temp files in one process.
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// A fresh `.fluffmind-<pid>-<seq>.tmp` in `dir`: never indexed, and never committed by a
/// snapshot (`snapshot::EXCLUDE_TEMP`).
pub fn temp_path(dir: &Path) -> PathBuf {
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    dir.join(format!(".fluffmind-{}-{seq}.tmp", std::process::id()))
}

/// Replace `path` with `content` atomically, creating parent directories.
pub async fn write_atomic(path: &Path, content: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    tokio::fs::create_dir_all(dir).await?;
    let tmp = temp_path(dir);
    let written = match tokio::fs::write(&tmp, content).await {
        Ok(()) => tokio::fs::rename(&tmp, path).await,
        Err(e) => Err(e),
    };
    if written.is_err() {
        let _ = tokio::fs::remove_file(&tmp).await;
    }
    written
}

/// Owner-only bits for the data dir and for the files holding secrets (unix; elsewhere the
/// profile folder's ACLs apply).
pub const PRIVATE_DIR: u32 = 0o700;
pub const PRIVATE_FILE: u32 = 0o600;

/// Drops the bits of `path` outside `mode`; true when it changed something. A missing path
/// is left alone.
pub fn tighten(path: &Path, mode: u32) -> std::io::Result<bool> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let current = match std::fs::metadata(path) {
            Ok(meta) => meta.permissions().mode() & 0o777,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e),
        };
        if current & !mode != 0 {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(current & mode))?;
            return Ok(true);
        }
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
    Ok(false)
}

/// `create_dir_all`, then the directory itself owner-only.
pub fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    tighten(dir, PRIVATE_DIR).map(|_| ())
}

/// Creates `path` empty and owner-only if missing (before SQLite opens it, so its WAL files
/// copy those bits).
pub fn touch_private(path: &Path) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.append(true).create(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, PRIVATE_FILE);
    options.open(path).map(|_| ())
}

/// `write_atomic` for a file holding a secret: the temp file is owner-only from its
/// creation, and the directory too.
pub fn write_private(path: &Path, content: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let dir = path.parent().unwrap_or(Path::new("."));
    create_private_dir(dir)?;
    let tmp = temp_path(dir);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, PRIVATE_FILE);
    let written = options
        .open(&tmp)
        .and_then(|mut file| file.write_all(content))
        .and_then(|()| std::fs::rename(&tmp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}
