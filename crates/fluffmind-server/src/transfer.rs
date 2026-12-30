//! Export and import of one vault as a `.zip` (PRD-055 O6–O8, card android-3).
//!
//! `GET /api/vaults/{vault}/export` (`read`): the vault's files and empty folders, byte for
//! byte. History and trash live in the data dir, so they are never in it; dot entries, temp
//! files and file-manager junk are left out (`sync_excluded`), and no symlink is followed.
//!
//! `POST /api/vaults/{vault}/import` (`write`), the raw zip as the body: nothing is ever
//! overwritten. A file already there with the same bytes is left (`identical`), a different one
//! keeps its place and the imported one is saved beside it (`renamed`). Every entry goes
//! through the guards below; one refused entry never stops the others.
//!
//! Both are per vault in the path: no device credential and no relay to a remote vault
//! (`server::device_route`, `remote::proxy`).

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use serde::Serialize;
use serde_json::json;
use tokio::io::{AsyncSeekExt, AsyncWriteExt};
use tokio_stream::StreamExt;
use tokio_util::io::ReaderStream;
use zip::read::ZipFile;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::attachments::{sanitize_name, tree_limit, type_of_name};
use crate::server::{content_type_is, ApiError, Shared};
use crate::snapshot::Actor;
use crate::vault::{sync_excluded, sync_open, Vault, FOLDER_MARKER};

/// What an export may hold and an import accepts. The same numbers both ways, so an export
/// always imports back.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Bytes of one file, unpacked.
    pub file: u64,
    /// Bytes of all files, unpacked.
    pub total: u64,
    /// Files and folders.
    pub entries: usize,
    /// Bytes of the zip itself.
    pub archive: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            file: 100 * 1024 * 1024,
            total: 2 * 1024 * 1024 * 1024,
            entries: 20_000,
            archive: 2 * 1024 * 1024 * 1024,
        }
    }
}

/// The most of a zip read to list its entries: bounds the memory a hostile central directory
/// takes.
const LISTING_BUDGET: u64 = 32 * 1024 * 1024;

/// One export is built at a time: each holds its vault's write lock and a temp zip on disk.
/// Saves waiting for the lock go before the next one.
static BUILDING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// An upload that sends nothing for this long is dropped (408).
const UPLOAD_IDLE: Duration = Duration::from_secs(30);

pub(crate) fn routes() -> Router<Shared> {
    Router::new()
        .route("/api/vaults/{vault}/export", get(export))
        // The upload streams to disk under its own cap, not the router's `BODY_LIMIT`.
        .route(
            "/api/vaults/{vault}/import",
            post(import).layer(DefaultBodyLimit::disable()),
        )
}

fn internal(e: impl std::fmt::Display) -> ApiError {
    ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string())
}

fn too_large(reason: &'static str, message: String) -> Response {
    (
        StatusCode::PAYLOAD_TOO_LARGE,
        Json(json!({ "error": message, "reason": reason })),
    )
        .into_response()
}

/// A temp file with no name left on disk: gone with its last handle, whatever happens.
fn spool(dir: &Path) -> std::io::Result<File> {
    let path = crate::fsio::temp_path(dir);
    let mut options = std::fs::OpenOptions::new();
    options.read(true).write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.open(&path)?;
    std::fs::remove_file(&path)?;
    Ok(file)
}

/// What goes into a vault's export: `(vault path, size)` of each file and the folders holding
/// none, both sorted.
#[derive(Default)]
struct Listing {
    files: Vec<(String, u64)>,
    folders: Vec<String>,
}

/// Why an export cannot be made whole: it is refused rather than cut short.
enum Incomplete {
    Io(std::io::Error),
    /// A file whose name is not UTF-8 would be left out silently. Its path in the vault.
    Name(PathBuf),
}

impl From<std::io::Error> for Incomplete {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<Incomplete> for ApiError {
    fn from(e: Incomplete) -> Self {
        match e {
            Incomplete::Io(e) => internal(e),
            Incomplete::Name(path) => ApiError::new(
                StatusCode::CONFLICT,
                &format!(
                    "Rename this file first, its name is not UTF-8: {}",
                    path.display()
                ),
            ),
        }
    }
}

/// Whether a vault path is part of the vault's export, and may be written by an import.
fn in_scope(vault: &Vault, rel: &str) -> bool {
    vault.in_roots(rel)
}

/// An entry's name as `unpack` writes it, for whoever judges the entry before that: UTF-8
/// (with the flag or not, as macOS writes it), else the zip format's old code page.
fn entry_name<R: Read + ?Sized>(entry: &ZipFile<'_, R>) -> String {
    match std::str::from_utf8(entry.name_raw()) {
        Ok(name) => name.to_string(),
        Err(_) => entry.name().map_or_else(
            |_| String::from_utf8_lossy(entry.name_raw()).into_owned(),
            |name| name.into_owned(),
        ),
    }
}

fn list(vault: &Vault) -> Result<Listing, Incomplete> {
    let root = vault.root();
    let mut listing = Listing::default();
    let mut stack = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, rel)) = stack.pop() {
        let mut empty = true;
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if !kind.is_dir() && !kind.is_file() {
                continue;
            }
            let Ok(name) = entry.file_name().into_string() else {
                // A dot name is left out anyway.
                if entry.file_name().to_string_lossy().starts_with('.') {
                    continue;
                }
                let path = entry.path();
                let inside = path.strip_prefix(root).unwrap_or(Path::new("?"));
                return Err(Incomplete::Name(inside.to_path_buf()));
            };
            if sync_excluded(&name) {
                continue;
            }
            let child = match rel.is_empty() {
                true => name,
                false => format!("{rel}/{name}"),
            };
            empty = false;
            if kind.is_dir() {
                stack.push((entry.path(), child));
            } else if in_scope(vault, &child) {
                listing.files.push((child, entry.metadata()?.len()));
            }
        }
        if empty && !rel.is_empty() && in_scope(vault, &rel) {
            listing.folders.push(rel);
        }
    }
    listing.files.sort();
    listing.folders.sort();
    Ok(listing)
}

/// The `413` of a vault too large to export, naming what is over.
fn over(listing: &Listing, limits: Limits) -> Option<Response> {
    if listing.files.len() + listing.folders.len() > limits.entries {
        return Some(too_large(
            "too-many",
            format!("The vault holds more than {} files", limits.entries),
        ));
    }
    if let Some((path, _)) = listing.files.iter().find(|(_, size)| *size > limits.file) {
        return Some(too_large(
            "file-too-large",
            format!("A file is too large to export: {path}"),
        ));
    }
    let total: u64 = listing.files.iter().map(|(_, size)| size).sum();
    (total > limits.total || zipped_at_most(listing) > limits.archive)
        .then(|| too_large("too-large", "The vault is too large to export".to_string()))
}

/// No zip of `listing` is larger: the files as they are (deflate adds less than 1/1024 to
/// those it cannot shrink), and each name twice with its headers. Told before building it.
fn zipped_at_most(listing: &Listing) -> u64 {
    let entry = |name: &String| 128 + 2 * name.len() as u64;
    let files: u64 = listing
        .files
        .iter()
        .map(|(name, size)| size + size / 1024 + entry(name))
        .sum();
    files + listing.folders.iter().map(entry).sum::<u64>() + 128
}

fn pack(vault: &Vault, listing: &Listing, out: File, limits: Limits) -> Result<File, ApiError> {
    let options = SimpleFileOptions::default().unix_permissions(0o644);
    let mut zip = ZipWriter::new(out);
    for folder in &listing.folders {
        zip.add_directory(format!("{folder}/"), options.unix_permissions(0o755))
            .map_err(internal)?;
    }
    for (path, _) in &listing.files {
        // Images (but SVG, which is text) and PDFs are compressed already.
        let method = match type_of_name(path) {
            Some(mime) if mime != "image/svg+xml" => CompressionMethod::Stored,
            _ => CompressionMethod::Deflated,
        };
        let opened =
            sync_open(&vault.root().join(path)).map_err(|e| internal(format!("{path}: {e}")))?;
        // Removed by another program since it was listed.
        let Some((file, _)) = opened else {
            continue;
        };
        zip.start_file(path.as_str(), options.compression_method(method))
            .map_err(internal)?;
        let copied = std::io::copy(&mut file.take(limits.file + 1), &mut zip)
            .map_err(|e| internal(format!("{path}: {e}")))?;
        if copied > limits.file {
            return Err(internal(format!("{path} grew during the export")));
        }
    }
    let mut out = zip.finish().map_err(internal)?;
    out.seek(SeekFrom::Start(0)).map_err(internal)?;
    Ok(out)
}

/// `GET /api/vaults/{vault}/export`: the zip, named after the vault. `?check=1` answers only
/// `{ files }`, or the refusal, without building it.
async fn export(
    State(state): State<Shared>,
    UrlPath(vault_id): UrlPath<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Response, ApiError> {
    let vault = crate::server::vault(&state, &vault_id)?;
    let limits = state.transfer_limits();
    let check = params.contains_key("check");
    let _turn = match check {
        true => None,
        false => Some(BUILDING.lock().await),
    };
    // Under the write lock: a move meanwhile would take a file out of the listing's reach.
    let held = vault.write_lock().lock_owned().await;
    if check {
        let listing = tokio::task::spawn_blocking(move || {
            let listing = list(&vault);
            drop(held);
            listing
        })
        .await
        .map_err(internal)??;
        return Ok(over(&listing, limits)
            .unwrap_or_else(|| Json(json!({ "files": listing.files.len() })).into_response()));
    }
    let dir = state.spool_dir();
    let built = tokio::task::spawn_blocking(move || {
        let listing = list(&vault)?;
        if let Some(refused) = over(&listing, limits) {
            return Ok(Err(refused));
        }
        let file = pack(&vault, &listing, spool(&dir).map_err(internal)?, limits)?;
        drop(held);
        Ok::<_, ApiError>(Ok(file))
    })
    .await
    .map_err(internal)??;
    let file = match built {
        Ok(file) => file,
        Err(refused) => return Ok(refused),
    };
    let size = file.metadata().map_err(internal)?.len();
    let name = sanitize_name(&format!("{}.zip", state.vault_name(&vault_id)));
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (header::CONTENT_LENGTH, size.to_string()),
            (header::CONTENT_DISPOSITION, attachment_named(&name)),
            (header::CACHE_CONTROL, "private, no-store".to_string()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
        ],
        Body::from_stream(ReaderStream::new(tokio::fs::File::from_std(file))),
    )
        .into_response())
}

/// `attachment` with the file name twice: an ASCII fallback and the UTF-8 original (RFC 6266).
/// `name` is a sanitized one: no quote, backslash or control character.
fn attachment_named(name: &str) -> String {
    let ascii: String = name
        .chars()
        .map(|c| if c.is_ascii_graphic() { c } else { '_' })
        .collect();
    let encoded: String = name
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{encoded}")
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    added: Vec<String>,
    identical: Vec<String>,
    renamed: Vec<Renamed>,
    refused: Vec<Refused>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Renamed {
    path: String,
    saved_as: String,
}

#[derive(Debug, Serialize)]
struct Refused {
    path: String,
    reason: &'static str,
}

/// `POST /api/vaults/{vault}/import`, the zip's raw bytes as the body: `{ added, identical,
/// renamed: [{ path, savedAs }], refused: [{ path, reason }] }`.
async fn import(
    State(state): State<Shared>,
    Extension(actor): Extension<Actor>,
    UrlPath(vault_id): UrlPath<String>,
    headers: HeaderMap,
    body: Body,
) -> Result<Response, ApiError> {
    // The gate also lets JSON through: this route takes raw bytes only.
    if !content_type_is(&headers, "application/octet-stream") {
        return Err(ApiError::new(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "Content-Type must be application/octet-stream",
        ));
    }
    let cross_site = headers
        .get("sec-fetch-site")
        .is_some_and(|v| v.as_bytes().eq_ignore_ascii_case(b"cross-site"));
    if cross_site {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "Cross-site upload refused",
        ));
    }
    let vault = crate::server::vault(&state, &vault_id)?;
    let snapshot = crate::server::snapshotter(&state, &vault_id)?;
    let limits = state.transfer_limits();
    let over_archive = || too_large("too-large", "The zip is too large to import".to_string());
    let promised = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    if promised.is_some_and(|length| length > limits.archive) {
        return Ok(over_archive());
    }
    let mut file = tokio::fs::File::from_std(spool(&state.spool_dir()).map_err(internal)?);
    let mut stream = body.into_data_stream();
    let mut size = 0u64;
    loop {
        let chunk = match tokio::time::timeout(UPLOAD_IDLE, stream.next()).await {
            Err(_) => {
                return Err(ApiError::new(
                    StatusCode::REQUEST_TIMEOUT,
                    "The upload stalled: nothing received for 30 s",
                ))
            }
            Ok(None) => break,
            Ok(Some(Err(_))) => return Err(ApiError::bad_request("The upload was interrupted")),
            Ok(Some(Ok(chunk))) => chunk,
        };
        size += chunk.len() as u64;
        if size > limits.archive {
            return Ok(over_archive());
        }
        file.write_all(&chunk).await.map_err(internal)?;
    }
    file.flush().await.map_err(internal)?;
    file.seek(SeekFrom::Start(0)).await.map_err(internal)?;
    let file = file.into_std().await;

    // Its own task: a caller going away never cuts the import before its events.
    tokio::spawn(async move {
        let held = vault.write_lock().lock_owned().await;
        let opened = tokio::task::spawn_blocking(move || open_archive(file, limits))
            .await
            .map_err(internal)??;
        let mut archive = match opened {
            Ok(opened) => opened,
            Err(refused) => return Ok(refused),
        };
        // A GitHub vault's repository keeps its caps (ADR-026 § 7).
        if snapshot.counts_tree() {
            let into = vault.clone();
            let (back, bytes, count) = tokio::task::spawn_blocking(move || {
                let (bytes, count) = additions(&into, &mut archive, limits);
                (archive, bytes, count)
            })
            .await
            .map_err(internal)?;
            archive = back;
            if count > 0
                && !snapshot.tree_room_for(bytes, count).await.map_err(|e| {
                    // Git's words name folders of the server: for its log only.
                    eprintln!("fluffmind: import: {e}");
                    internal("Could not check the size of the repository")
                })?
            {
                return Ok(tree_limit());
            }
        }
        let writing = vault.clone();
        let (report, written, held) = tokio::task::spawn_blocking(move || {
            let (report, written) = unpack(&writing, archive, limits);
            (report, written, held)
        })
        .await
        .map_err(internal)?;
        // Counted before the lock goes: no upload or commit comes between (`tree_room`).
        for (path, size) in &written {
            snapshot.tree_uploaded(path, *size).await;
        }
        drop(held);
        if !written.is_empty() {
            vault.rescan();
            let paths = written.into_iter().map(|(path, _)| path);
            state.emit_imported(&actor, &vault_id, paths);
        }
        Ok::<_, ApiError>(Json(report).into_response())
    })
    .await
    .map_err(internal)?
}

/// A reader that stops after `left` bytes.
struct Budget {
    file: File,
    left: Arc<AtomicU64>,
}

impl Read for Budget {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self.left.load(Ordering::Relaxed);
        if left == 0 && !buf.is_empty() {
            return Err(std::io::Error::other(
                "the zip's list of files is too large",
            ));
        }
        let take = buf.len().min(usize::try_from(left).unwrap_or(usize::MAX));
        let read = self.file.read(&mut buf[..take])?;
        self.left.fetch_sub(read as u64, Ordering::Relaxed);
        Ok(read)
    }
}

impl Seek for Budget {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.file.seek(pos)
    }
}

/// The bytes and the number of files an import would add: the entries it can place whose
/// path does not hold the same bytes already.
fn additions(vault: &Vault, archive: &mut ZipArchive<Budget>, limits: Limits) -> (u64, u64) {
    let (mut bytes, mut count) = (0u64, 0u64);
    for index in 0..archive.len() {
        let Ok(mut entry) = archive.by_index(index) else {
            continue;
        };
        let size = entry.size();
        let Ok(rel) = entry_path(vault, &entry_name(&entry)) else {
            continue;
        };
        if entry.is_dir() || size > limits.file {
            continue;
        }
        let there = match sync_open(&vault.root().join(rel)) {
            Ok(Some((mut file, meta))) if meta.len() == size => same_stream(&mut file, &mut entry),
            _ => false,
        };
        if !there {
            bytes = bytes.saturating_add(size);
            count += 1;
        }
    }
    (bytes, count)
}

/// The zip; `Err` is the refusal of a whole zip (not a zip, too many entries, too much in
/// all), before anything is written.
fn open_archive(
    file: File,
    limits: Limits,
) -> Result<Result<ZipArchive<Budget>, Response>, ApiError> {
    let left = Arc::new(AtomicU64::new(LISTING_BUDGET));
    let reader = Budget {
        file,
        left: left.clone(),
    };
    let Ok(mut archive) = ZipArchive::new(reader) else {
        return Err(ApiError::bad_request("This file is not a readable zip"));
    };
    left.store(u64::MAX, Ordering::Relaxed);
    if archive.len() > limits.entries {
        return Ok(Err(too_large(
            "too-many",
            format!("The zip holds more than {} files", limits.entries),
        )));
    }
    let mut unpacked = 0u64;
    for index in 0..archive.len() {
        let entry = archive
            .by_index_raw(index)
            .map_err(|_| ApiError::bad_request("This file is not a readable zip"))?;
        unpacked = unpacked.saturating_add(entry.size());
    }
    if unpacked > limits.total {
        return Ok(Err(too_large(
            "too-large",
            "The zip unpacks to too much".to_string(),
        )));
    }
    Ok(Ok(archive))
}

/// Whether a name is no path inside a folder, on any system: absolute (a `C:` drive or a
/// leading backslash too), an empty, `.` or `..` segment (between backslashes too), or a NUL.
/// Other backslashes and colons are ordinary characters of a name outside Windows.
fn escapes(rel: &str) -> bool {
    let first = rel.split(['/', '\\']).next().unwrap_or_default().as_bytes();
    let drive = first.len() == 2 && first[0].is_ascii_alphabetic() && first[1] == b':';
    drive
        || rel.contains('\0')
        || rel.starts_with('\\')
        || rel.split('/').any(|s| s.is_empty() || s == ".")
        || rel.split(['/', '\\']).any(|s| s == "..")
}

/// What Windows also reads as another path: a backslash (a separator), a colon anywhere (a
/// drive-relative `C:x`, which replaces the folder it is joined to, or a data stream), and a
/// folder written as an 8.3 short name (`GIT~1` is `.git`).
fn escapes_on_windows(rel: &str) -> bool {
    let short = |s: &str| {
        s.split_once('~')
            .is_some_and(|(_, after)| after.starts_with(|c: char| c.is_ascii_digit()))
    };
    let folders = rel.rsplit_once('/').map_or("", |(folders, _)| folders);
    rel.contains(['\\', ':']) || folders.split('/').any(short)
}

/// An entry's name as a vault path (no trailing `/`), or why it can never be one.
fn entry_path(vault: &Vault, name: &str) -> Result<String, &'static str> {
    let rel = name.strip_suffix('/').unwrap_or(name);
    if escapes(rel) || (cfg!(windows) && escapes_on_windows(rel)) {
        return Err("unsafe-path");
    }
    if sync_excluded(rel) {
        return Err("hidden");
    }
    if !in_scope(vault, rel) {
        return Err("outside-roots");
    }
    Ok(rel.to_string())
}

/// Creates the folders of `rel` under the root one by one, never through a symlink or a file.
fn make_folder(root: &Path, rel: &str) -> Result<PathBuf, &'static str> {
    let mut dir = root.to_path_buf();
    for segment in rel.split('/').filter(|s| !s.is_empty()) {
        dir.push(segment);
        for retry in [true, false] {
            match std::fs::symlink_metadata(&dir) {
                Ok(meta) if meta.is_dir() => break,
                Ok(meta) if meta.is_symlink() => return Err("symlinked-folder"),
                Ok(_) => return Err("not-a-folder"),
                Err(e) if retry && e.kind() == std::io::ErrorKind::NotFound => {
                    match std::fs::create_dir(&dir) {
                        Ok(()) => break,
                        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                        Err(e) => return Err(io_reason(&e)),
                    }
                }
                Err(e) => return Err(io_reason(&e)),
            }
        }
    }
    Ok(dir)
}

fn io_reason(e: &std::io::Error) -> &'static str {
    match e.kind() {
        std::io::ErrorKind::InvalidFilename => "bad-name",
        _ => {
            eprintln!("fluffmind: import: {e}");
            "write-failed"
        }
    }
}

/// `name.ext`, then `name (imported).ext`, `name (imported 2).ext` …
fn imported_name(name: &str, n: usize) -> String {
    let (stem, ext) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    };
    match n {
        0 => name.to_string(),
        1 => format!("{stem} (imported){ext}"),
        n => format!("{stem} (imported {n}){ext}"),
    }
}

/// Whether `path` is a regular file holding exactly what `temp` holds.
fn same_bytes(path: &Path, temp: &Path) -> bool {
    let Ok(Some((mut a, a_meta))) = sync_open(path) else {
        return false;
    };
    let Ok(Some((mut b, b_meta))) = sync_open(temp) else {
        return false;
    };
    a_meta.len() == b_meta.len() && same_stream(&mut a, &mut b)
}

/// Whether `b` holds every byte of `a`, two streams of one length.
fn same_stream(a: &mut impl Read, b: &mut impl Read) -> bool {
    let (mut x, mut y) = (vec![0; 64 * 1024], vec![0; 64 * 1024]);
    loop {
        let read = match a.read(&mut x) {
            Ok(0) => return true,
            Ok(read) => read,
            Err(_) => return false,
        };
        if b.read_exact(&mut y[..read]).is_err() || x[..read] != y[..read] {
            return false;
        }
    }
}

enum Placed {
    Added,
    Identical,
    Renamed(String),
}

/// Moves `temp` to `name` in `folder`, or beside whatever different is there. Never replaces.
fn place(folder: &Path, temp: &Path, name: &str) -> Result<Placed, &'static str> {
    let warned = AtomicBool::new(false);
    for n in 0..1000 {
        let candidate = imported_name(name, n);
        let target = folder.join(&candidate);
        match std::fs::symlink_metadata(&target) {
            Ok(_) if same_bytes(&target, temp) => return Ok(Placed::Identical),
            Ok(_) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(io_reason(&e)),
        }
        match crate::fsio::rename_noreplace(temp, &target, &warned) {
            Ok(()) if n == 0 => return Ok(Placed::Added),
            Ok(()) => return Ok(Placed::Renamed(candidate)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(io_reason(&e)),
        }
    }
    Err("name-taken")
}

/// Writes the entries into the vault; returns the report and `(path, size)` of each file (or
/// new folder) on disk now.
fn unpack(
    vault: &Vault,
    mut archive: ZipArchive<Budget>,
    limits: Limits,
) -> (Report, Vec<(String, u64)>) {
    let mut report = Report::default();
    let mut written = Vec::new();
    let mut folders = Vec::new();
    let mut total = 0u64;
    for index in 0..archive.len() {
        let (name, is_dir, mode) = match archive.by_index_raw(index) {
            Ok(entry) => (
                entry_name(&entry),
                entry.is_dir(),
                entry.unix_mode().map_or(0, |mode| mode & 0o170_000),
            ),
            Err(_) => continue,
        };
        let mut refuse = |reason| {
            report.refused.push(Refused {
                path: name.clone(),
                reason,
            });
        };
        match mode {
            0o120_000 => {
                refuse("symlink");
                continue;
            }
            0 | 0o100_000 | 0o040_000 => {}
            _ => {
                refuse("special");
                continue;
            }
        }
        let rel = match entry_path(vault, &name) {
            Ok(rel) => rel,
            Err(reason) => {
                refuse(reason);
                continue;
            }
        };
        if is_dir {
            folders.push(rel);
            continue;
        }
        let (parent, file_name) = rel.rsplit_once('/').unwrap_or(("", &rel));
        let folder = match make_folder(vault.root(), parent) {
            Ok(folder) => folder,
            Err(reason) => {
                refuse(reason);
                continue;
            }
        };
        let temp = crate::fsio::temp_path(&folder);
        let room = limits.file.min(limits.total - total);
        let placed = extract(&mut archive, index, &temp, room).and_then(|size| {
            total += size;
            place(&folder, &temp, file_name).map(|placed| (placed, size))
        });
        // Gone already when it was renamed to its final name.
        let _ = std::fs::remove_file(&temp);
        match placed {
            Ok((Placed::Added, size)) => {
                written.push((rel.clone(), size));
                report.added.push(rel);
            }
            Ok((Placed::Identical, _)) => report.identical.push(rel),
            Ok((Placed::Renamed(candidate), size)) => {
                let saved_as = match parent {
                    "" => candidate,
                    parent => format!("{parent}/{candidate}"),
                };
                written.push((saved_as.clone(), size));
                report.renamed.push(Renamed {
                    path: rel,
                    saved_as,
                });
            }
            Err(reason) => refuse(reason),
        }
    }
    // After the files: only a folder left empty needs the marker that keeps it listed.
    for rel in folders {
        match make_folder(vault.root(), &rel) {
            Ok(dir) => {
                let empty = std::fs::read_dir(&dir).is_ok_and(|mut d| d.next().is_none());
                if empty && std::fs::write(dir.join(FOLDER_MARKER), "").is_ok() {
                    written.push((format!("{rel}/{FOLDER_MARKER}"), 0));
                }
            }
            Err(reason) => report.refused.push(Refused { path: rel, reason }),
        }
    }
    (report, written)
}

/// Unpacks one entry into `temp` (new), at most `room` bytes whatever its header says.
fn extract(
    archive: &mut ZipArchive<Budget>,
    index: usize,
    temp: &Path,
    room: u64,
) -> Result<u64, &'static str> {
    let entry = archive.by_index(index).map_err(|_| "unreadable")?;
    let mut out = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temp)
        .map_err(|e| io_reason(&e))?;
    let mut limited = entry.take(room.saturating_add(1));
    let mut buf = vec![0; 64 * 1024];
    let mut size = 0u64;
    loop {
        // A bad checksum or an unsupported compression shows here.
        let read = limited.read(&mut buf).map_err(|_| "unreadable")?;
        if read == 0 {
            return Ok(size);
        }
        size += read as u64;
        if size > room {
            return Err("too-large");
        }
        out.write_all(&buf[..read]).map_err(|e| io_reason(&e))?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_that_leave_a_folder() {
        for name in [
            "../a", "a/..", "a\\..\\b", "/a", "\\a", "C:/a", "C:\\a", "a//b",
        ] {
            assert!(escapes(name), "{name}");
        }
        // A file another system names so comes back from its own export.
        for name in ["Q: open.md", "notes/a:b.md", "a\\b.md", "a~1.md", "..."] {
            assert!(!escapes(name), "{name}");
        }
        for name in [
            "notes/C:payload.bat",
            "sub/C:dir/x",
            "a\\b.md",
            "a.md:stream",
            "GIT~1/hooks/pre-commit",
            "notes/GIT~2/x",
        ] {
            assert!(escapes_on_windows(name), "{name}");
        }
        for name in ["a.md", "report~1.md", "~/notes.md", "a~b/c.md"] {
            assert!(!escapes_on_windows(name), "{name}");
        }
    }
}
