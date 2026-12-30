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

/// `rename(2)` that never replaces an existing `to` (`AlreadyExists` instead), also against
/// another program creating it meanwhile: `renamex_np(RENAME_EXCL)` on macOS,
/// `renameat2(RENAME_NOREPLACE)` on Linux and Android (as a raw syscall: older musl lacks the
/// wrapper).
// shortcut: elsewhere (Windows, a file system refusing the flag) a check then a plain rename,
// racing a program that creates `to` in between; a `MoveFileExW` call would close it on Windows.
// A file system refusing the flag is logged once per `warned` (one per vault).
pub fn rename_noreplace(
    from: &Path,
    to: &Path,
    warned: &std::sync::atomic::AtomicBool,
) -> std::io::Result<()> {
    #[cfg(any(target_os = "macos", target_os = "linux", target_os = "android"))]
    {
        use std::os::unix::ffi::OsStrExt;
        let c_path = |path: &Path| {
            std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(std::io::Error::other)
        };
        let (from_c, to_c) = (c_path(from)?, c_path(to)?);
        // SAFETY: both are valid NUL-terminated paths that outlive the call.
        #[cfg(target_os = "macos")]
        let done = unsafe { libc::renamex_np(from_c.as_ptr(), to_c.as_ptr(), libc::RENAME_EXCL) };
        // SAFETY: as above; `renameat2` takes two directory fds, two paths and the flags.
        #[cfg(any(target_os = "linux", target_os = "android"))]
        let done = unsafe {
            libc::syscall(
                libc::SYS_renameat2,
                libc::AT_FDCWD,
                from_c.as_ptr(),
                libc::AT_FDCWD,
                to_c.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        };
        if done == 0 {
            return Ok(());
        }
        let error = std::io::Error::last_os_error();
        if !matches!(
            error.raw_os_error(),
            Some(libc::EINVAL | libc::ENOSYS | libc::ENOTSUP)
        ) {
            return Err(error);
        }
        if !warned.swap(true, std::sync::atomic::Ordering::Relaxed) {
            eprintln!(
                "fluffmind: WARNING: the file system of {} refuses no-replace renames ({error}): \
                 moves check the target first, so a file another program creates at that very \
                 moment could be replaced",
                to.parent().unwrap_or(to).display()
            );
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "android")))]
    let _ = warned;
    if std::fs::symlink_metadata(to).is_ok() {
        return Err(std::io::ErrorKind::AlreadyExists.into());
    }
    std::fs::rename(from, to)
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
/// creation, and the directory too. Durable once it returns: the file is synced before the
/// rename and the folder after it (a crash never leaves an empty file under `path`).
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
        .and_then(|mut file| {
            file.write_all(content)?;
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&tmp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written?;
    // The rename itself (a folder cannot be opened this way on Windows).
    #[cfg(unix)]
    std::fs::File::open(dir)?.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    fn rename_noreplace(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
        super::rename_noreplace(from, to, &AtomicBool::new(false))
    }

    #[test]
    fn rename_noreplace_never_replaces_a_file_or_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b, c) = (
            dir.path().join("a"),
            dir.path().join("b"),
            dir.path().join("c"),
        );
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        std::fs::create_dir(&c).unwrap();
        for to in [&b, &c] {
            let error = rename_noreplace(&a, to).unwrap_err();
            assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists, "{to:?}");
        }
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "b");
        rename_noreplace(&a, &dir.path().join("d")).unwrap();
        assert!(!a.exists());
        assert_eq!(std::fs::read_to_string(dir.path().join("d")).unwrap(), "a");
    }
}
