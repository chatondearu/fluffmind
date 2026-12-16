//! The `webdav` sync module (card sync-2, ADR-031 § 2.2, PRD-050 B4a): a vault backed up to, or
//! synced with, a WebDAV folder (Nextcloud, ownCloud, a NAS, Apache `mod_dav`), hand-rolled on
//! `reqwest` (`net::client`: the origin rule, no redirect, no proxy) with `quick-xml` for
//! multistatus answers.
//!
//! - Listing: `PROPFIND Depth: infinity`; a server that refuses it (Apache's default, some
//!   Nextcloud setups) or cuts it gets a `Depth: 1` walk, one folder at a time. Any folder that
//!   fails fails the listing (no partial listing ever reaches the planner).
//! - Tags: `getetag`, else `getlastmodified` + size (`lm:` prefix).
//! - Writes: `PUT` with `If-None-Match: *` (create-only) or `If-Match` (over a strong ETag);
//!   `DELETE` with `If-Match`; a weak ETag or an `lm:` tag is checked by a `PROPFIND Depth: 0`
//!   just before (a narrow race, never a lost byte: the next run sees the tag change).
//! - Missing parent folders are made with `MKCOL` (on a 409, Apache's 403 / 500, or sabre/dav's
//!   404 to a `PUT`) and the request retried once.
//! - Moves: `MOVE` with `Overwrite: F` (a 412 is an existing destination, never replaced).
//! - Auth: HTTP Basic with `user` and `password`; the password is never logged or answered.

use std::collections::{BTreeSet, HashSet, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use percent_encoding::percent_decode_str;
use quick_xml::events::Event;
use quick_xml::Reader;
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_TYPE, ETAG};
use reqwest::{Method, StatusCode, Url};
use zeroize::Zeroizing;

use super::{
    BackendError, BackendResult, BackendSpec, BoxFuture, Caps, Put, RemoteEntry, Settings,
    SyncBackend, Tag,
};
use crate::modules::{Field, FieldType, ModuleSpec, Scope};

pub static MODULE: ModuleSpec = ModuleSpec {
    id: "webdav",
    scope: Scope::Vault,
    network: true,
    schema: &[
        Field {
            name: "url",
            kind: FieldType::Url,
            required: true,
            default: None,
            options: &[],
            label: "modules.webdav.url",
            help: Some("modules.webdav.urlHelp"),
            location: true,
        },
        Field {
            name: "folder",
            kind: FieldType::String,
            required: false,
            default: None,
            options: &[],
            label: "modules.webdav.folder",
            help: Some("modules.webdav.folderHelp"),
            location: true,
        },
        Field {
            name: "user",
            kind: FieldType::String,
            required: true,
            default: None,
            options: &[],
            label: "modules.webdav.user",
            help: None,
            location: true,
        },
        Field {
            name: "password",
            kind: FieldType::Secret,
            // Required: a changed origin drops it, so the target stops until it is typed again
            // (ADR-031 § 3) instead of calling the new origin without credentials.
            required: true,
            default: None,
            options: &[],
            label: "modules.webdav.password",
            help: Some("modules.webdav.passwordHelp"),
            location: false,
        },
    ],
    i18n_prefix: "modules.webdav",
};

pub static BACKEND: BackendSpec = BackendSpec {
    module: &MODULE,
    build,
};

/// The largest multistatus answer read (a 5 000-file vault lists in about 3 MB).
const LIST_CAP: usize = 64 * 1024 * 1024;
/// The most folders a `Depth: 1` walk visits, and files a listing holds (a server-side loop).
const MAX_FOLDERS: usize = 20_000;
/// The error of a body over its cap (a file `get` answers it as `BackendError::TooLarge`).
const TOO_LARGE: &str = "the WebDAV answer is too large";
const MAX_FILES: usize = 200_000;

const PROPFIND_BODY: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<d:propfind xmlns:d="DAV:"><d:prop><d:resourcetype/><d:getetag/><d:getlastmodified/><d:getcontentlength/></d:prop></d:propfind>"#;

struct WebDav {
    http: reqwest::Client,
    /// The `url` setting, path ending in `/`: where missing folders are made from.
    root: Url,
    /// `folder`'s segments under `root` (decoded).
    folder: Vec<String>,
    /// `root` + `folder`, ending in `/`: the target's location.
    base: Url,
    user: Option<String>,
    password: Option<Zeroizing<String>>,
    /// File writes refused with a 403 in a row (`file_write`).
    refused: AtomicUsize,
}

/// After this many file writes refused in a row, a scratch file checks whether the account can
/// write there at all (a read-only share stops the target as `forbidden` instead of listing
/// every file).
const READ_ONLY_AFTER: usize = 3;

fn build(settings: &Settings) -> Result<Box<dyn SyncBackend>, String> {
    let url = settings.value("url").unwrap_or_default().trim();
    let mut root = Url::parse(url).map_err(|_| "url is not a valid address".to_string())?;
    // Credentials go in `user` and `password` only (a URL is shown and logged).
    if !root.username().is_empty() || root.password().is_some() {
        return Err("The address must not hold a user name or password".into());
    }
    root.set_query(None);
    root.set_fragment(None);
    if !root.path().ends_with('/') {
        let path = format!("{}/", root.path());
        root.set_path(&path);
    }
    let folder: Vec<String> = settings
        .value("folder")
        .unwrap_or_default()
        .split('/')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    if folder.iter().any(|s| s == "." || s == "..") {
        return Err("folder must not hold . or .. segments".into());
    }
    let base = join(&root, folder.iter().map(String::as_str), true);
    // The origin rule by mode (ADR-031 § 3): checked here and on each connection.
    let http = super::net::client(&settings.net, &root)?;
    Ok(Box::new(WebDav {
        http,
        root,
        folder,
        base,
        user: settings
            .value("user")
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .map(str::to_string),
        password: settings
            .secret("password")
            .map(|p| Zeroizing::new(p.into())),
        refused: AtomicUsize::new(0),
    }))
}

/// `base` with `segments` appended (each percent-encoded); `dir` ends it with `/`.
fn join<'a>(base: &Url, segments: impl IntoIterator<Item = &'a str>, dir: bool) -> Url {
    let mut url = base.clone();
    if let Ok(mut path) = url.path_segments_mut() {
        path.pop_if_empty().extend(segments);
        if dir {
            path.push("");
        }
    }
    url
}

/// The decoded, non-empty segments of a URL path; `None` when one is not UTF-8 or holds a `/`.
fn segments(path: &str) -> Option<Vec<String>> {
    path.split('/')
        .filter(|s| !s.is_empty())
        .map(|s| {
            let decoded = percent_decode_str(s).decode_utf8().ok()?;
            (!decoded.contains('/')).then(|| decoded.into_owned())
        })
        .collect()
}

/// An `href` of a multistatus answer as a path relative to `base` (`/`-separated, decoded);
/// `None` for `base` itself, a resource outside it, or a name the engine cannot hold.
fn relative(base: &Url, href: &str) -> Option<String> {
    let url = base.join(href).ok()?;
    if url.origin() != base.origin() {
        return None;
    }
    let base_segments = segments(base.path())?;
    let all = segments(url.path())?;
    let rest = all.strip_prefix(base_segments.as_slice())?;
    (!rest.is_empty()).then(|| rest.join("/"))
}

/// An `href` that is not under `base` at all (a proxy that rewrites paths, another prefix):
/// such an answer must fail the listing, never read as an empty folder.
fn outside(base: &Url, href: &str) -> bool {
    let Ok(url) = base.join(href) else {
        return true;
    };
    if url.origin() != base.origin() {
        return true;
    }
    let lossy = |path: &str| -> Vec<String> {
        path.split('/')
            .filter(|s| !s.is_empty())
            .map(|s| percent_decode_str(s).decode_utf8_lossy().into_owned())
            .collect()
    };
    !lossy(url.path()).starts_with(&lossy(base.path()))
}

/// One `response` of a multistatus answer, its `200` props merged.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Item {
    pub href: String,
    pub collection: bool,
    pub etag: Option<String>,
    pub modified: Option<String>,
    pub size: Option<u64>,
}

impl Item {
    /// `getetag`, else `lm:<getlastmodified>:<size>`; `None` with neither.
    fn tag(&self) -> Option<Tag> {
        match (&self.etag, &self.modified) {
            (Some(etag), _) if !etag.is_empty() => Some(Tag(etag.clone())),
            (_, Some(modified)) if !modified.is_empty() => {
                Some(Tag(format!("lm:{modified}:{}", self.size.unwrap_or(0))))
            }
            _ => None,
        }
    }
}

/// A strong ETag a precondition header can carry (`"…"`); a weak one (`W/"…"`) or an `lm:`
/// tag never matches `If-Match` (RFC 9110 § 13.1.1: strong comparison).
fn strong(tag: &Tag) -> Option<HeaderValue> {
    let t = tag.0.as_str();
    (t.len() >= 2 && t.starts_with('"') && t.ends_with('"'))
        .then(|| HeaderValue::from_str(t).ok())
        .flatten()
}

/// `HTTP/1.1 207 Multi-Status` → 207.
fn status_code(line: &str) -> Option<u16> {
    line.split_whitespace().nth(1)?.parse().ok()
}

#[derive(Default)]
struct Props {
    collection: bool,
    etag: Option<String>,
    modified: Option<String>,
    size: Option<u64>,
    status: Option<u16>,
}

/// The `response`s of a `207 Multi-Status` body. A response whose own status is not 2xx (a
/// member the server could not list, a `507` cut) fails the whole answer: the listing would
/// not be whole.
pub(crate) fn parse_multistatus(xml: &str) -> Result<Vec<Item>, String> {
    let bad = |e: &dyn std::fmt::Display| format!("unreadable PROPFIND answer: {e}");
    let mut reader = Reader::from_str(xml);
    let mut items = Vec::new();
    let mut item: Option<Item> = None;
    let mut item_status: Option<u16> = None;
    let mut props: Option<Props> = None;
    // The leaf element whose text is being read, and that text.
    let mut field: Option<String> = None;
    let mut text = String::new();
    // A body cut at a clean element boundary still parses: only the closing `multistatus` says
    // every response arrived (a dropped one would read as a remote delete).
    let mut closed = false;
    loop {
        match reader.read_event().map_err(|e| bad(&e))? {
            Event::Start(e) => {
                let name = e.local_name().as_ref().to_string();
                match name.as_str() {
                    "response" => {
                        item = Some(Item::default());
                        item_status = None;
                    }
                    "propstat" => props = Some(Props::default()),
                    "collection" => {
                        if let Some(p) = props.as_mut() {
                            p.collection = true;
                        }
                    }
                    "href" | "getetag" | "getlastmodified" | "getcontentlength" | "status" => {
                        field = Some(name);
                        text.clear();
                    }
                    _ => {}
                }
            }
            Event::Empty(e) => {
                if e.local_name().as_ref() == "collection" {
                    if let Some(p) = props.as_mut() {
                        p.collection = true;
                    }
                }
            }
            Event::Text(t) if field.is_some() => text.push_str(&t.xml10_content()),
            Event::CData(t) if field.is_some() => text.push_str(&t.xml10_content()),
            Event::GeneralRef(r) if field.is_some() => {
                match r.resolve_char_ref().map_err(|e| bad(&e))? {
                    Some(c) => text.push(c),
                    None => {
                        let name = r.xml10_content();
                        let resolved = quick_xml::escape::resolve_predefined_entity(&name)
                            .ok_or_else(|| bad(&format!("unknown entity &{name};")))?;
                        text.push_str(resolved);
                    }
                }
            }
            Event::End(e) => {
                let name = e.local_name().as_ref().to_string();
                if field.as_deref() == Some(name.as_str()) {
                    field = None;
                    let value = text.trim().to_string();
                    match (name.as_str(), props.as_mut(), item.as_mut()) {
                        ("href", None, Some(item)) if item.href.is_empty() => item.href = value,
                        ("status", None, Some(_)) => item_status = status_code(&value),
                        ("status", Some(p), _) => p.status = status_code(&value),
                        ("getetag", Some(p), _) => p.etag = Some(value),
                        ("getlastmodified", Some(p), _) => p.modified = Some(value),
                        ("getcontentlength", Some(p), _) => p.size = value.parse().ok(),
                        _ => {}
                    }
                    continue;
                }
                match name.as_str() {
                    "propstat" => {
                        if let (Some(p), Some(item)) = (props.take(), item.as_mut()) {
                            // A propstat without its status, or 2xx, holds found props.
                            if p.status.is_none_or(|s| (200..300).contains(&s)) {
                                item.collection |= p.collection;
                                item.etag = p.etag.or(item.etag.take());
                                item.modified = p.modified.or(item.modified.take());
                                item.size = p.size.or(item.size);
                            }
                        }
                    }
                    "response" => {
                        if let Some(item) = item.take() {
                            if let Some(status) = item_status.filter(|s| !(200..300).contains(s)) {
                                return Err(format!("{} answers {status}", item.href));
                            }
                            items.push(item);
                        }
                    }
                    "multistatus" => closed = true,
                    _ => {}
                }
            }
            Event::Eof if closed => break,
            Event::Eof => return Err(bad(&"the answer was cut")),
            _ => {}
        }
    }
    Ok(items)
}

fn other(e: impl std::fmt::Display) -> BackendError {
    BackendError::Other(e.to_string())
}

/// A status that is not the success the call wanted.
fn refusal(status: StatusCode, what: &str) -> BackendError {
    match status.as_u16() {
        401 => BackendError::SignedOut(format!("401 Unauthorized ({what})")),
        403 => BackendError::Forbidden(format!("403 Forbidden ({what})")),
        404 => BackendError::NotFound,
        412 => BackendError::Precondition,
        s if (300..400).contains(&s) => BackendError::Other(format!(
            "{what}: the server answers with a redirect ({s}); give the WebDAV address it redirects to"
        )),
        s => BackendError::Other(format!("{what}: HTTP {s}")),
    }
}

/// A transport failure, without the URL's query (none is ever sent) or any secret. The deepest
/// cause is what the user can act on (a refused address, a DNS or TLS failure).
fn transport(e: reqwest::Error) -> BackendError {
    let cause = std::iter::successors(std::error::Error::source(&e), |s| s.source())
        .last()
        .map(|s| s.to_string())
        .unwrap_or_default();
    match (e.is_timeout(), e.is_connect()) {
        (true, _) => other("the WebDAV server did not answer in time"),
        (_, true) => other(format!("cannot reach the WebDAV server: {cause}")),
        _ => other(format!("the WebDAV call failed: {e}")),
    }
}

impl WebDav {
    fn file_url(&self, path: &str) -> Url {
        join(&self.base, path.split('/'), false)
    }

    async fn send(
        &self,
        method: Method,
        url: Url,
        headers: HeaderMap,
        body: Option<Vec<u8>>,
    ) -> BackendResult<reqwest::Response> {
        let mut request = self.http.request(method, url).headers(headers);
        if let Some(user) = &self.user {
            request = request.basic_auth(user, self.password.as_ref().map(|p| p.as_str()));
        }
        if let Some(body) = body {
            request = request.body(body);
        }
        request.send().await.map_err(transport)
    }

    /// The whole body, at most `cap` bytes (else an error).
    async fn body(mut response: reqwest::Response, cap: usize) -> BackendResult<Vec<u8>> {
        let mut out = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(transport)? {
            if out.len() + chunk.len() > cap {
                return Err(other(TOO_LARGE));
            }
            out.extend_from_slice(&chunk);
        }
        Ok(out)
    }

    /// `PROPFIND` of `url` at `depth`: its items, or the refusal.
    async fn propfind(&self, url: &Url, depth: &'static str) -> BackendResult<Vec<Item>> {
        let mut headers = HeaderMap::new();
        headers.insert("Depth", HeaderValue::from_static(depth));
        headers.insert(
            CONTENT_TYPE,
            HeaderValue::from_static("application/xml; charset=utf-8"),
        );
        let method = Method::from_bytes(b"PROPFIND").map_err(other)?;
        let response = self
            .send(
                method,
                url.clone(),
                headers,
                Some(PROPFIND_BODY.as_bytes().to_vec()),
            )
            .await?;
        let status = response.status();
        if status != StatusCode::MULTI_STATUS {
            return Err(refusal(status, &format!("PROPFIND Depth: {depth}")));
        }
        let body = Self::body(response, LIST_CAP).await?;
        let text = String::from_utf8(body).map_err(|_| other("PROPFIND answer is not UTF-8"))?;
        parse_multistatus(&text).map_err(BackendError::Other)
    }

    /// The file `path`'s current item (`PROPFIND Depth: 0`).
    async fn stat(&self, path: &str) -> BackendResult<Item> {
        self.propfind(&self.file_url(path), "0")
            .await?
            .into_iter()
            .next()
            .ok_or(BackendError::NotFound)
    }

    async fn tag_of(&self, path: &str) -> BackendResult<Tag> {
        self.stat(path)
            .await?
            .tag()
            .ok_or_else(|| other(format!("{path}: the server gives no ETag nor date")))
    }

    /// The precondition a header cannot carry: `path` is still at `want`.
    async fn still_at(&self, path: &str, want: &Tag) -> BackendResult<()> {
        match self.tag_of(path).await {
            Ok(tag) if &tag == want => Ok(()),
            Ok(_) | Err(BackendError::NotFound) => Err(BackendError::Precondition),
            Err(e) => Err(e),
        }
    }

    /// The files under `base` from `items` (a listing of `folder`), and the sub-folders to walk.
    fn sort(
        &self,
        items: Vec<Item>,
        folder: Option<&str>,
        files: &mut Vec<RemoteEntry>,
        folders: &mut Vec<String>,
    ) -> BackendResult<()> {
        for item in items {
            let Some(path) = relative(&self.base, &item.href) else {
                if outside(&self.base, &item.href) {
                    return Err(other(format!(
                        "the server answers for {}, outside the target's folder",
                        item.href
                    )));
                }
                // The folder itself, or a name the engine cannot hold (left alone there).
                continue;
            };
            if item.collection {
                if Some(path.as_str()) != folder {
                    folders.push(path);
                }
                continue;
            }
            let tag = item
                .tag()
                .ok_or_else(|| other(format!("{path}: the server gives no ETag nor date")))?;
            files.push(RemoteEntry {
                path,
                size: item.size.unwrap_or(0),
                tag,
            });
            if files.len() > MAX_FILES {
                return Err(other("the WebDAV folder holds too many files"));
            }
        }
        Ok(())
    }

    /// `Depth: 1`, one folder at a time from `queue` (`None` is the target's folder), adding to
    /// `files`; any folder that fails fails the listing.
    async fn walk(
        &self,
        mut queue: VecDeque<Option<String>>,
        mut files: Vec<RemoteEntry>,
    ) -> BackendResult<Vec<RemoteEntry>> {
        let mut seen: BTreeSet<String> = queue.iter().flatten().cloned().collect();
        while let Some(folder) = queue.pop_front() {
            let url = match &folder {
                None => self.base.clone(),
                Some(path) => join(&self.base, path.split('/'), true),
            };
            let items = match self.propfind(&url, "1").await {
                Err(BackendError::NotFound) if folder.is_none() => return Ok(Vec::new()),
                Err(BackendError::NotFound) => {
                    return Err(other(format!(
                        "{}: a folder vanished during the listing",
                        folder.unwrap_or_default()
                    )))
                }
                result => result?,
            };
            let mut found = Vec::new();
            self.sort(items, folder.as_deref(), &mut files, &mut found)?;
            for path in found {
                if seen.insert(path.clone()) {
                    queue.push_back(Some(path));
                }
            }
            if seen.len() > MAX_FOLDERS {
                return Err(other("the WebDAV folder holds too many folders"));
            }
        }
        Ok(files)
    }

    /// `MKCOL` of every folder from `root` down to `path`'s parent (`folder`'s segments
    /// included); an existing one (405) is fine.
    async fn make_parents(&self, path: &str) -> BackendResult<()> {
        let mut parts: Vec<&str> = self.folder.iter().map(String::as_str).collect();
        let mut dirs: Vec<&str> = path.split('/').collect();
        dirs.pop();
        parts.extend(dirs);
        let method = Method::from_bytes(b"MKCOL").map_err(other)?;
        for n in 1..=parts.len() {
            let url = join(&self.root, parts[..n].iter().copied(), true);
            let response = self
                .send(method.clone(), url, HeaderMap::new(), None)
                .await?;
            match response.status().as_u16() {
                200..=299 | 405 => {}
                // A bare "not found" would read as the file's own; the address is what's missing.
                404 => return Err(other("MKCOL: folder missing at the WebDAV address (404)")),
                _ => return Err(refusal(response.status(), "MKCOL")),
            }
        }
        Ok(())
    }

    /// A server that ignores `If-None-Match: *` would let an upload replace a file another device
    /// wrote meanwhile (PRD-050 § Change detection): a scratch file is created twice, the second
    /// time create-only, and must be refused (412). The scratch file is removed either way.
    async fn check_create_only(&self) -> BackendResult<()> {
        let (url, first) = self.scratch_put().await?;
        if !first.is_success() {
            return Err(refusal(first, "PUT"));
        }
        let mut create_only = HeaderMap::new();
        create_only.insert("If-None-Match", HeaderValue::from_static("*"));
        let body = b"FluffMind connection test\n".to_vec();
        let second = self
            .send(Method::PUT, url.clone(), create_only, Some(body))
            .await;
        // Best effort: a left-over dot file is never synced (dot segments are skipped).
        let _ = self.send(Method::DELETE, url, HeaderMap::new(), None).await;
        match second?.status() {
            StatusCode::PRECONDITION_FAILED => Ok(()),
            s if s.is_success() => Err(other(
                "This WebDAV server ignores If-None-Match (create-only uploads), so a sync could overwrite another device's file: it is not supported",
            )),
            s => Err(refusal(s, "PUT")),
        }
    }

    /// A create-only `PUT` of a new scratch dot file (never synced) in the target's folder, its
    /// parents made: its URL and the answer's status. The caller removes it.
    async fn scratch_put(&self) -> BackendResult<(Url, StatusCode)> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let name = format!(".fluffmind-probe-{nanos}.tmp");
        let url = self.file_url(&name);
        let mut create_only = HeaderMap::new();
        create_only.insert("If-None-Match", HeaderValue::from_static("*"));
        let body = Arc::new(b"FluffMind connection test\n".to_vec());
        let status = self
            .write(&Method::PUT, &url, &create_only, Some(&body), &name)
            .await?
            .status();
        Ok((url, status))
    }

    /// `write` for a synced file: once the folders are there, a 403 is about this file alone (a
    /// name the server forbids, a locked file), listed against it while the run goes on. After
    /// `READ_ONLY_AFTER` in a row, a scratch file tells: refused too, the account cannot write
    /// there and the target stops; written, the count starts again.
    async fn file_write(
        &self,
        method: &Method,
        url: &Url,
        headers: &HeaderMap,
        body: Option<&Arc<Vec<u8>>>,
        path: &str,
    ) -> BackendResult<reqwest::Response> {
        let response = self.write(method, url, headers, body, path).await?;
        if response.status() != StatusCode::FORBIDDEN {
            if response.status().is_success() {
                self.refused.store(0, Ordering::Relaxed);
            }
            return Ok(response);
        }
        if self.refused.fetch_add(1, Ordering::Relaxed) + 1 >= READ_ONLY_AFTER {
            let (scratch, status) = self.scratch_put().await?;
            if status == StatusCode::FORBIDDEN {
                return Err(BackendError::Forbidden(
                    "403 on every write: this account cannot write to the folder".into(),
                ));
            }
            // Best effort: a left-over dot file is never synced.
            let _ = self
                .send(Method::DELETE, scratch, HeaderMap::new(), None)
                .await;
            self.refused.store(0, Ordering::Relaxed);
        }
        Err(other(format!("{path}: the server refuses this file (403)")))
    }

    /// Sends a write; on a 409 (a parent folder missing) makes the parents of `path` and sends
    /// it once more. Apache `mod_dav` (2.4.37 at least) answers a missing parent with a 403 on
    /// `PUT` and a 500 on `MOVE`, so those are retried the same way: a refused `MKCOL` stops the
    /// target, the second try's answer is the caller's. sabre/dav (Nextcloud, ownCloud) answers a
    /// `PUT` into a missing folder with a 404: retried too (a `MOVE`'s 404 is a missing source).
    async fn write(
        &self,
        method: &Method,
        url: &Url,
        headers: &HeaderMap,
        body: Option<&Arc<Vec<u8>>>,
        path: &str,
    ) -> BackendResult<reqwest::Response> {
        let go = || {
            self.send(
                method.clone(),
                url.clone(),
                headers.clone(),
                body.map(|b| b.to_vec()),
            )
        };
        let response = go().await?;
        let status = response.status();
        let missing_parent = matches!(
            status,
            StatusCode::CONFLICT | StatusCode::FORBIDDEN | StatusCode::INTERNAL_SERVER_ERROR
        ) || (status == StatusCode::NOT_FOUND && method == Method::PUT);
        if !missing_parent {
            return Ok(response);
        }
        self.make_parents(path).await?;
        go().await
    }
}

impl SyncBackend for WebDav {
    fn caps(&self) -> Caps {
        Caps { rename: true }
    }

    fn list(&self) -> BoxFuture<'_, Vec<RemoteEntry>> {
        Box::pin(async move {
            match self.propfind(&self.base, "infinity").await {
                Ok(items) => {
                    let (mut files, mut folders) = (Vec::new(), Vec::new());
                    self.sort(items, None, &mut files, &mut folders)?;
                    // sabre/dav (ownCloud, some Nextcloud setups) answers `Depth: infinity` as
                    // `Depth: 1` without saying so: a folder listed with nothing under it may be
                    // a folder whose content was left out, never read as empty. Walk those.
                    // Every folder with something listed under it: each path's parent.
                    let filled: HashSet<&str> = files
                        .iter()
                        .map(|f| f.path.as_str())
                        .chain(folders.iter().map(String::as_str))
                        .filter_map(|p| p.rsplit_once('/').map(|(dir, _)| dir))
                        .collect();
                    let unseen: VecDeque<Option<String>> = folders
                        .iter()
                        .filter(|f| !filled.contains(f.as_str()))
                        .map(|f| Some(f.clone()))
                        .collect();
                    self.walk(unseen, files).await
                }
                Err(BackendError::NotFound) => Ok(Vec::new()),
                Err(e @ BackendError::SignedOut(_)) => Err(e),
                // Refused (403 `propfind-finite-depth`, 400, 501…) or cut: one folder at a time.
                Err(_) => self.walk(VecDeque::from([None]), Vec::new()).await,
            }
        })
    }

    fn get<'a>(&'a self, path: &'a str, cap: u64) -> BoxFuture<'a, Vec<u8>> {
        Box::pin(async move {
            let response = self
                .send(Method::GET, self.file_url(path), HeaderMap::new(), None)
                .await?;
            if response.status() != StatusCode::OK {
                return Err(refusal(response.status(), "GET"));
            }
            match Self::body(response, cap as usize).await {
                Err(BackendError::Other(m)) if m == TOO_LARGE => Err(BackendError::TooLarge),
                answer => answer,
            }
        })
    }

    fn put<'a>(&'a self, path: &'a str, body: Vec<u8>, put: Put<'a>) -> BoxFuture<'a, Tag> {
        Box::pin(async move {
            let mut headers = HeaderMap::new();
            match put {
                Put::Create => {
                    headers.insert("If-None-Match", HeaderValue::from_static("*"));
                }
                Put::Over(tag) => match strong(tag) {
                    Some(value) => {
                        headers.insert("If-Match", value);
                    }
                    None => self.still_at(path, tag).await?,
                },
            }
            let url = self.file_url(path);
            let body = Arc::new(body);
            let response = self
                .file_write(&Method::PUT, &url, &headers, Some(&body), path)
                .await?;
            if !response.status().is_success() {
                return Err(refusal(response.status(), "PUT"));
            }
            // The answer's own ETag names the version written; another device's later write
            // would only show in a PROPFIND (a narrow race left to the next run's compare).
            let answered = response
                .headers()
                .get(ETAG)
                .and_then(|v| v.to_str().ok())
                .map(|v| Tag(v.to_string()))
                .filter(|t| strong(t).is_some());
            match answered {
                Some(tag) => Ok(tag),
                None => self.tag_of(path).await,
            }
        })
    }

    fn delete<'a>(&'a self, path: &'a str, if_match: Option<&'a Tag>) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let mut headers = HeaderMap::new();
            if let Some(tag) = if_match {
                match strong(tag) {
                    Some(value) => {
                        headers.insert("If-Match", value);
                    }
                    None => self.still_at(path, tag).await?,
                }
            }
            let response = self
                .send(Method::DELETE, self.file_url(path), headers, None)
                .await?;
            match response.status() {
                s if s.is_success() => Ok(()),
                s => Err(refusal(s, "DELETE")),
            }
        })
    }

    fn rename<'a>(&'a self, from: &'a str, to: &'a str) -> BoxFuture<'a, Tag> {
        Box::pin(async move {
            let target = self.file_url(to);
            let mut headers = HeaderMap::new();
            headers.insert(
                "Destination",
                HeaderValue::from_str(target.as_str()).map_err(other)?,
            );
            headers.insert("Overwrite", HeaderValue::from_static("F"));
            let method = Method::from_bytes(b"MOVE").map_err(other)?;
            let response = self
                .file_write(&method, &self.file_url(from), &headers, None, to)
                .await?;
            match response.status() {
                s if s.is_success() => self.tag_of(to).await,
                // `Overwrite: F` onto an existing destination (RFC 4918 § 9.9.4).
                StatusCode::PRECONDITION_FAILED => Err(BackendError::Exists),
                s => Err(refusal(s, "MOVE")),
            }
        })
    }

    fn probe(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            match self.propfind(&self.base, "0").await {
                Ok(_) => {}
                // The folder is made by the first upload: the address and the sign-in must work.
                Err(BackendError::NotFound) if !self.folder.is_empty() => {
                    match self.propfind(&self.root, "0").await {
                        Ok(_) => {}
                        Err(BackendError::NotFound) => {
                            return Err(other("No WebDAV folder at this address"))
                        }
                        Err(e) => return Err(e),
                    }
                }
                Err(BackendError::NotFound) => {
                    return Err(other("No WebDAV folder at this address"))
                }
                Err(e) => return Err(e),
            }
            self.check_create_only().await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::net::Rule;

    const NEXTCLOUD: &str = r#"<?xml version="1.0"?>
<d:multistatus xmlns:d="DAV:" xmlns:s="http://sabredav.org/ns" xmlns:oc="http://owncloud.org/ns" xmlns:nc="http://nextcloud.org/ns">
 <d:response>
  <d:href>/remote.php/dav/files/ana/Notes/</d:href>
  <d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype><d:getetag>&quot;6578a1&quot;</d:getetag><d:getlastmodified>Mon, 14 Dec 2026 10:00:00 GMT</d:getlastmodified></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat>
  <d:propstat><d:prop><d:getcontentlength/></d:prop><d:status>HTTP/1.1 404 Not Found</d:status></d:propstat>
 </d:response>
 <d:response>
  <d:href>/remote.php/dav/files/ana/Notes/caf%C3%A9%20%26%20th%C3%A9.md</d:href>
  <d:propstat><d:prop><d:resourcetype/><d:getetag>&quot;0b1c&quot;</d:getetag><d:getlastmodified>Mon, 14 Dec 2026 10:00:00 GMT</d:getlastmodified><d:getcontentlength>42</d:getcontentlength></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat>
 </d:response>
 <d:response>
  <d:href>/remote.php/dav/files/ana/Notes/sub/</d:href>
  <d:propstat><d:prop><d:resourcetype><d:collection/></d:resourcetype><d:getetag>"aa"</d:getetag></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat>
 </d:response>
</d:multistatus>"#;

    /// Apache `mod_dav_fs`: prefix `D:`, `lp1:` live props, `<D:collection/>`, full URL hrefs.
    const APACHE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<D:multistatus xmlns:D="DAV:" xmlns:ns0="DAV:">
<D:response xmlns:lp1="DAV:" xmlns:lp2="http://apache.org/dav/props/">
<D:href>http://nas.lan/dav/notes/a+b%20c.md</D:href>
<D:propstat>
<D:prop>
<lp1:resourcetype/>
<lp1:getcontentlength>7</lp1:getcontentlength>
<lp1:getlastmodified>Mon, 14 Dec 2026 10:00:00 GMT</lp1:getlastmodified>
<lp1:getetag>"7-5f1e2d3c4b5a6"</lp1:getetag>
</D:prop>
<D:status>HTTP/1.1 200 OK</D:status>
</D:propstat>
</D:response>
<D:response xmlns:lp1="DAV:">
<D:href>/dav/notes/deep/</D:href>
<D:propstat><D:prop><lp1:resourcetype><D:collection/></lp1:resourcetype></D:prop><D:status>HTTP/1.1 200 OK</D:status></D:propstat>
</D:response>
</D:multistatus>"#;

    #[test]
    fn nextcloud_answers_parse_with_encoded_names_and_collections() {
        let items = parse_multistatus(NEXTCLOUD).unwrap();
        assert_eq!(items.len(), 3);
        assert!(items[0].collection);
        assert_eq!(items[1].etag.as_deref(), Some("\"0b1c\""));
        assert_eq!(items[1].size, Some(42));
        assert!(!items[1].collection);
        assert!(items[2].collection);
        let base = Url::parse("https://cloud.example/remote.php/dav/files/ana/Notes/").unwrap();
        assert_eq!(relative(&base, &items[0].href), None);
        assert_eq!(
            relative(&base, &items[1].href).as_deref(),
            Some("café & thé.md")
        );
        assert_eq!(relative(&base, &items[2].href).as_deref(), Some("sub"));
    }

    #[test]
    fn apache_answers_parse_with_full_url_hrefs() {
        let items = parse_multistatus(APACHE).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].tag(), Some(Tag("\"7-5f1e2d3c4b5a6\"".into())));
        assert!(items[1].collection);
        let base = Url::parse("http://nas.lan/dav/notes/").unwrap();
        // `+` is a plain character in a path.
        assert_eq!(relative(&base, &items[0].href).as_deref(), Some("a+b c.md"));
        assert_eq!(relative(&base, &items[1].href).as_deref(), Some("deep"));
        // Outside the base, or a name holding an encoded `/`: never listed.
        assert_eq!(relative(&base, "/dav/other/x.md"), None);
        assert_eq!(relative(&base, "/dav/notes/a%2Fb.md"), None);
        // …but only the first fails the listing: a rewritten prefix is never an empty folder.
        assert!(outside(&base, "/dav/other/x.md"));
        assert!(outside(&base, "/notes/x.md"));
        assert!(!outside(&base, "/dav/notes/a%2Fb.md"));
        assert!(!outside(&base, "/dav/notes/"));
        assert!(!outside(&base, "http://nas.lan/dav/notes"));
        // An absolute href naming another host is never this folder's, and fails the listing.
        assert_eq!(relative(&base, "http://other.lan/dav/notes/x.md"), None);
        assert!(outside(&base, "http://other.lan/dav/notes/x.md"));
        // Same host, another scheme or port: another origin.
        for href in [
            "https://nas.lan/dav/notes/x.md",
            "http://nas.lan:8080/dav/notes/x.md",
        ] {
            assert_eq!(relative(&base, href), None, "{href}");
            assert!(outside(&base, href), "{href}");
        }
    }

    #[test]
    fn a_member_that_failed_fails_the_answer() {
        let cut = r#"<d:multistatus xmlns:d="DAV:"><d:response><d:href>/dav/</d:href><d:status>HTTP/1.1 507 Insufficient Storage</d:status></d:response></d:multistatus>"#;
        assert!(parse_multistatus(cut).unwrap_err().contains("507"));
        // A body cut between two elements reads as cut, never as a shorter listing.
        let whole = r#"<d:multistatus xmlns:d="DAV:"><d:response><d:href>/dav/a.md</d:href></d:response><d:response><d:href>/dav/b.md</d:href></d:response></d:multistatus>"#;
        assert_eq!(parse_multistatus(whole).unwrap().len(), 2);
        let cut_at = whole.find("<d:response><d:href>/dav/b.md").unwrap();
        assert!(parse_multistatus(&whole[..cut_at])
            .unwrap_err()
            .contains("cut"));
        let before_close = whole.find("</d:multistatus>").unwrap();
        assert!(parse_multistatus(&whole[..before_close]).is_err());
        assert!(parse_multistatus("<d:multistatus xmlns:d=\"DAV:\"><d:response>").is_err());
        assert!(parse_multistatus("").is_err());
        assert!(parse_multistatus("<a><b></a>").is_err());
    }

    #[test]
    fn tags_are_the_etag_else_the_date_and_size() {
        let mut item = Item {
            etag: Some("W/\"x\"".into()),
            modified: Some("Mon".into()),
            size: Some(3),
            ..Item::default()
        };
        assert_eq!(item.tag(), Some(Tag("W/\"x\"".into())));
        // A weak ETag or a date never goes in `If-Match`.
        assert!(strong(&item.tag().unwrap()).is_none());
        assert!(strong(&Tag("\"x\"".into())).is_some());
        item.etag = None;
        assert_eq!(item.tag(), Some(Tag("lm:Mon:3".into())));
        assert!(strong(&item.tag().unwrap()).is_none());
        item.modified = None;
        assert_eq!(item.tag(), None);
    }

    #[test]
    fn file_urls_encode_each_segment() {
        let base = join(
            &Url::parse("https://nas.lan/dav/").unwrap(),
            ["My Notes"],
            true,
        );
        assert_eq!(base.as_str(), "https://nas.lan/dav/My%20Notes/");
        let file = join(&base, "a #1/b?.md".split('/'), false);
        assert_eq!(
            file.as_str(),
            "https://nas.lan/dav/My%20Notes/a%20%231/b%3F.md"
        );
        assert_eq!(
            relative(&base, file.as_str()).as_deref(),
            Some("a #1/b?.md")
        );
    }

    #[test]
    fn build_keeps_to_the_origin_rule() {
        let settings = |url: &str, net: Rule| {
            let mut s = Settings {
                net,
                ..Settings::default()
            };
            s.values.insert("url".into(), url.into());
            s
        };
        let open = |url: &str| build(&settings(url, Rule::Open));
        assert!(open("http://127.0.0.1:8080/dav").is_ok());
        assert!(open("http://[::1]:8080/dav").is_ok());
        assert!(open("https://192.168.1.2/dav").is_ok());
        assert!(open("http://192.168.1.2/dav").is_err());
        assert!(open("http://localhost/dav").is_err());
        assert!(open("https://me:pw@nas.lan/dav").is_err());
        let mut dots = settings("https://nas.lan/dav", Rule::Open);
        dots.values.insert("folder".into(), "a/../b".into());
        assert!(build(&dots).is_err());
        // Team mode, a non-admin's origin: https only, never an internal address.
        let guarded = |url: &str| build(&settings(url, Rule::default()));
        assert!(guarded("https://cloud.example.org/dav").is_ok());
        assert!(guarded("http://127.0.0.1:8080/dav").is_err());
        assert!(guarded("https://192.168.1.2/dav").is_err());
        let listed = Rule::Guarded {
            allowed: vec!["https://192.168.1.2".into()],
        };
        assert!(build(&settings("https://192.168.1.2/dav", listed)).is_ok());
    }

    // Team mode checks the address each connection gets: a name that resolves to loopback is
    // refused before any byte leaves, so the WebDAV calls never reach it.
    #[tokio::test]
    async fn a_guarded_target_never_connects_to_an_internal_address() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut settings = Settings::default();
        settings
            .values
            .insert("url".into(), format!("https://localhost:{port}/dav/"));
        let backend = build(&settings).unwrap();
        let error = match backend.list().await {
            Err(BackendError::Other(m)) => m,
            other => panic!("{:?}", other.map(|l| l.len())),
        };
        assert!(error.contains("local or private address"), "{error}");
        let accepted =
            tokio::time::timeout(std::time::Duration::from_millis(50), listener.accept()).await;
        assert!(accepted.is_err());
    }
}
