//! Atomic file replacement, copied from `fluffmind-daemon` (frozen, PLAN-043 R1).
//! The Nuxt app may read the same vault concurrently: never expose a half-written file,
//! so write a temp file in the same directory and rename it over.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

/// Distinguishes concurrent temp files in one process.
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Replace `path` with `content` atomically, creating parent directories.
pub async fn write_atomic(path: &Path, content: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    tokio::fs::create_dir_all(dir).await?;
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".fluffmind-{}-{seq}.tmp", std::process::id()));
    let written = match tokio::fs::write(&tmp, content).await {
        Ok(()) => tokio::fs::rename(&tmp, path).await,
        Err(e) => Err(e),
    };
    if written.is_err() {
        let _ = tokio::fs::remove_file(&tmp).await;
    }
    written
}
