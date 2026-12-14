//! The `s3` sync module (card sync-3, ADR-031 § 2.1–2.2, PRD-050 B4a): a vault backed up to, or
//! synced with, a bucket prefix of any S3 store (AWS, Backblaze B2, Cloudflare R2, Wasabi, MinIO,
//! Garage, Hetzner). Hand-rolled on `reqwest`: SigV4 (`sha2` + `hmac`), `ListObjectsV2` (pages of
//! 1 000, keys URL-encoded), `GetObject`, `PutObject` (multipart above 16 MiB), `DeleteObject`,
//! `CopyObject`. Path-style (`https://host/bucket/key`) or virtual-hosted
//! (`https://bucket.host/key`) addressing. A tag is the object's ETag, opaque (quotes dropped).
//!
//! **Conditional writes.** Providers differ, so the backend finds out once per process and
//! location (`detect`, and again on every Test connection) with two hidden objects
//! (`<prefix>.fluffmind-probe-<random>`, removed after; dot names are never synced):
//! - `If-None-Match: *` and `If-Match` on `PutObject` both refused with 412 → every upload carries
//!   its precondition (`Put::Create` → `If-None-Match: *`, `Put::Over` → `If-Match`);
//! - otherwise each upload and delete first reads the object's ETag (`HEAD`) and refuses on a
//!   mismatch. The window between that read and the write is not closed; a change in the much
//!   longer window between the listing and the write is caught.
//! - a `CopyObject` with `If-None-Match: *` onto an existing key refused too → `rename` is a copy
//!   that never replaces, then a delete; else `rename` is `Unsupported` and the engine uploads
//!   the file under its new name and deletes the old one (ADR-031 § 2.1, § 2.4).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hmac::{Hmac, Mac};
use quick_xml::events::Event;
use reqwest::header::{HeaderMap, ETAG};
use reqwest::{Method, StatusCode, Url};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use super::engine::PULL_CAP;
use super::{
    BackendError, BackendResult, BackendSpec, BoxFuture, Caps, Put, RemoteEntry, Settings,
    SyncBackend, Tag,
};
use crate::modules::{Field, FieldType, ModuleSpec, Scope};

const fn field(
    name: &'static str,
    kind: FieldType,
    required: bool,
    default: Option<&'static str>,
    label: &'static str,
    help: Option<&'static str>,
    location: bool,
) -> Field {
    Field {
        name,
        kind,
        required,
        default,
        options: &[],
        label,
        help,
        location,
    }
}

pub static MODULE: ModuleSpec = ModuleSpec {
    id: "s3",
    scope: Scope::Vault,
    network: true,
    schema: &[
        field(
            "endpoint",
            FieldType::Url,
            true,
            None,
            "modules.s3.endpoint",
            Some("modules.s3.endpointHelp"),
            true,
        ),
        field(
            "region",
            FieldType::String,
            false,
            Some(DEFAULT_REGION),
            "modules.s3.region",
            Some("modules.s3.regionHelp"),
            false,
        ),
        field(
            "bucket",
            FieldType::String,
            true,
            None,
            "modules.s3.bucket",
            None,
            true,
        ),
        field(
            "prefix",
            FieldType::String,
            false,
            None,
            "modules.s3.prefix",
            Some("modules.s3.prefixHelp"),
            true,
        ),
        field(
            "access_key_id",
            FieldType::String,
            true,
            None,
            "modules.s3.accessKeyId",
            None,
            false,
        ),
        field(
            "secret_access_key",
            FieldType::Secret,
            true,
            None,
            "modules.s3.secretAccessKey",
            None,
            false,
        ),
        field(
            "path_style",
            FieldType::Bool,
            false,
            Some("false"),
            "modules.s3.pathStyle",
            Some("modules.s3.pathStyleHelp"),
            false,
        ),
    ],
    i18n_prefix: "modules.s3",
};

pub static BACKEND: BackendSpec = BackendSpec {
    module: &MODULE,
    build,
};

const DEFAULT_REGION: &str = "us-east-1";
/// Uploads above this go in parts (PRD-050 § Attachments and size limits).
const MULTIPART_ABOVE: usize = 16 * 1024 * 1024;
/// One part of a multipart upload (S3's floor is 5 MiB but for the last part).
const PART_SIZE: usize = 8 * 1024 * 1024;
/// The most read of an error answer, a listing page, or a small XML result.
const ERROR_CAP: usize = 64 * 1024;
const PAGE_CAP: usize = 8 * 1024 * 1024;
const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
const USER_AGENT: &str = concat!("FluffMind/", env!("CARGO_PKG_VERSION"));

/// What a store answered to the conditional requests of `detect`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Detected {
    /// `If-None-Match: *` and `If-Match` on `PutObject`.
    put: bool,
    /// `CopyObject` with `If-None-Match: *` refuses an existing destination.
    copy: bool,
}

/// `detect`'s answers per location and key, for this process.
fn detected_cache() -> &'static Mutex<HashMap<String, Detected>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Detected>>> = OnceLock::new();
    CACHE.get_or_init(Mutex::default)
}

/// The signing credentials (AWS SigV4).
struct Creds {
    key_id: String,
    secret: Zeroizing<String>,
    region: String,
}

struct S3 {
    http: reqwest::Client,
    scheme: String,
    /// `host[:port]` as requested: the bucket's own host in virtual-hosted addressing.
    host: String,
    /// `/<bucket>` in path-style addressing, else empty.
    bucket_path: String,
    /// `x-amz-copy-source`'s bucket.
    bucket: String,
    /// The target's folder in the bucket: empty, or `a/b/`.
    prefix: String,
    creds: Creds,
    detected: OnceLock<Detected>,
}

fn other(e: impl std::fmt::Display) -> BackendError {
    BackendError::Other(e.to_string())
}

fn build(settings: &Settings) -> Result<Box<dyn SyncBackend>, String> {
    let endpoint = Url::parse(settings.value("endpoint").unwrap_or_default())
        .map_err(|_| "\"endpoint\" is not a URL".to_string())?;
    check_endpoint(&endpoint)?;
    let bucket = settings.value("bucket").unwrap_or_default().trim();
    let path_style = settings.value("path_style") == Some("true");
    check_bucket(bucket, path_style)?;
    let prefix = normalize_prefix(settings.value("prefix").unwrap_or_default())?;
    let host = endpoint.host_str().unwrap_or_default();
    let port = endpoint.port().map(|p| format!(":{p}")).unwrap_or_default();
    let (host, bucket_path) = match path_style {
        true => (format!("{host}{port}"), format!("/{}", uri_encode(bucket, false))),
        false => {
            if endpoint.domain().is_none() {
                return Err("Virtual-hosted addressing needs a host name: turn on path-style addressing for an IP address".into());
            }
            (format!("{bucket}.{host}{port}"), String::new())
        }
    };
    let region = settings
        .value("region")
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .unwrap_or(DEFAULT_REGION);
    // reqwest's rustls without its default provider (aws-lc-rs): ring, once per process.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        // A proxy would be one more host seeing the signed requests.
        .no_proxy()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(60))
        .build()
        .map_err(|_| "The HTTP client does not start (TLS setup)".to_string())?;
    Ok(Box::new(S3 {
        http,
        scheme: endpoint.scheme().to_string(),
        host,
        bucket_path,
        bucket: bucket.to_string(),
        prefix,
        creds: Creds {
            key_id: settings
                .value("access_key_id")
                .unwrap_or_default()
                .trim()
                .to_string(),
            secret: Zeroizing::new(
                settings
                    .secret("secret_access_key")
                    .unwrap_or_default()
                    .to_string(),
            ),
            region: region.to_string(),
        },
        detected: OnceLock::new(),
    }))
}

/// The endpoint is an origin: `https` (or `http`), no user info, path, query or fragment.
fn check_endpoint(url: &Url) -> Result<(), String> {
    if !matches!(url.scheme(), "https" | "http") || url.host_str().is_none() {
        return Err("\"endpoint\" must be an https:// address".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("\"endpoint\" must not hold a user name or password".into());
    }
    if url.path() != "/" || url.query().is_some() || url.fragment().is_some() {
        return Err(
            "\"endpoint\" is the store's address only (no path): the bucket and prefix are their own settings"
                .into(),
        );
    }
    Ok(())
}

/// A bucket name: DNS-shaped for virtual-hosted addressing, S3's legacy set with path-style.
fn check_bucket(bucket: &str, path_style: bool) -> Result<(), String> {
    let dns = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.';
    let legacy = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_');
    let ok = match path_style {
        true => (1..=255).contains(&bucket.len()) && bucket.chars().all(legacy),
        false => (3..=63).contains(&bucket.len()) && bucket.chars().all(dns),
    };
    match ok {
        true => Ok(()),
        false => Err(format!("\"{bucket}\" is not a valid bucket name")),
    }
}

/// `/notes/fluff/` → `notes/fluff/`; empty stays empty; no empty, `.` or `..` segment.
fn normalize_prefix(prefix: &str) -> Result<String, String> {
    let trimmed = prefix.trim().trim_matches('/');
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed
        .split('/')
        .any(|s| s.is_empty() || s == "." || s == ".." || s.contains('\\'))
    {
        return Err("\"prefix\" must be a folder path such as notes/fluffmind".into());
    }
    Ok(format!("{trimmed}/"))
}

/// RFC 3986 encoding as SigV4 wants it: unreserved characters kept, `/` kept in a path.
fn uri_encode(text: &str, keep_slash: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(byte as char)
            }
            b'/' if keep_slash => out.push('/'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// A key of a listing asked with `encoding-type=url` (`+` is a space there), as UTF-8.
fn url_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' => {
                let hex = text.get(i + 1..i + 3)?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 2;
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8(out).ok()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hmac(key: &[u8], data: &str) -> Vec<u8> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC takes any key length");
    mac.update(data.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

/// One request to sign (AWS Signature Version 4).
struct Signing<'a> {
    method: &'a str,
    /// The canonical (already encoded) path.
    path: &'a str,
    /// Raw query pairs: encoded and sorted here.
    query: &'a [(&'a str, &'a str)],
    /// Every header to sign, `host` and `x-amz-date` included.
    headers: &'a [(&'a str, &'a str)],
    payload_hash: &'a str,
    /// `YYYYMMDDTHHMMSSZ`.
    amz_date: &'a str,
    service: &'a str,
}

/// The canonical query string: each name and value encoded, sorted.
fn canonical_query(query: &[(&str, &str)]) -> String {
    let mut pairs: Vec<(String, String)> = query
        .iter()
        .map(|(k, v)| (uri_encode(k, false), uri_encode(v, false)))
        .collect();
    pairs.sort();
    pairs
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&")
}

/// The `Authorization` header of `req` signed with `creds`.
fn authorization(creds: &Creds, req: &Signing<'_>) -> String {
    let mut headers: Vec<(String, String)> = req
        .headers
        .iter()
        .map(|(k, v)| {
            let value = v.split_whitespace().collect::<Vec<_>>().join(" ");
            (k.to_ascii_lowercase(), value)
        })
        .collect();
    headers.sort();
    let signed = headers
        .iter()
        .map(|(k, _)| k.as_str())
        .collect::<Vec<_>>()
        .join(";");
    let canonical_headers: String = headers.iter().map(|(k, v)| format!("{k}:{v}\n")).collect();
    let canonical = format!(
        "{}\n{}\n{}\n{canonical_headers}\n{signed}\n{}",
        req.method,
        req.path,
        canonical_query(req.query),
        req.payload_hash
    );
    let day = &req.amz_date[..8];
    let scope = format!("{day}/{}/{}/aws4_request", creds.region, req.service);
    let to_sign = format!(
        "AWS4-HMAC-SHA256\n{}\n{scope}\n{}",
        req.amz_date,
        sha256_hex(canonical.as_bytes())
    );
    let secret = Zeroizing::new(format!("AWS4{}", creds.secret.as_str()));
    let key = hmac(secret.as_bytes(), day);
    let key = hmac(&key, &creds.region);
    let key = hmac(&key, req.service);
    let key = hmac(&key, "aws4_request");
    let signature = hex(&hmac(&key, &to_sign));
    format!(
        "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed}, Signature={signature}",
        creds.key_id
    )
}

/// Now as SigV4's `YYYYMMDDTHHMMSSZ`.
fn amz_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let iso = crate::agent::iso(secs);
    format!(
        "{}T{}Z",
        iso[..10].replace('-', ""),
        iso[11..19].replace(':', "")
    )
}

/// The leaf texts of an XML document, each with its element path (`Root/Child/Leaf`), in order;
/// `Root/Child` itself is given with `None` when it ends (a record's end).
fn xml_walk(xml: &str, mut each: impl FnMut(&str, Option<&str>)) -> Result<(), String> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut path: Vec<String> = Vec::new();
    let mut text = String::new();
    let mut leaf = false;
    loop {
        match reader.read_event().map_err(|e| e.to_string())? {
            Event::Start(e) => {
                path.push(e.local_name().as_ref().to_string());
                text.clear();
                leaf = true;
            }
            Event::Empty(e) => {
                let name = e.local_name().as_ref().to_string();
                each(&format!("{}/{name}", path.join("/")), Some(""));
            }
            Event::Text(t) => text.push_str(&t.xml10_content()),
            Event::CData(t) => text.push_str(&t.xml10_content()),
            Event::GeneralRef(r) => {
                let name = r.xml10_content();
                match r.resolve_char_ref().map_err(|e| e.to_string())? {
                    Some(c) => text.push(c),
                    None => text.push_str(
                        quick_xml::escape::resolve_predefined_entity(&name)
                            .ok_or_else(|| format!("unknown entity &{name};"))?,
                    ),
                }
            }
            Event::End(_) => {
                let joined = path.join("/");
                each(&joined, leaf.then_some(text.as_str()));
                path.pop();
                text.clear();
                leaf = false;
            }
            Event::Eof => break,
            _ => {}
        }
    }
    match path.is_empty() {
        true => Ok(()),
        false => Err("cut XML document".into()),
    }
}

/// The first text at `want` (`Root/…/Leaf`), if any.
fn xml_text(xml: &str, want: &str) -> Option<String> {
    let mut found = None;
    xml_walk(xml, |path, text| {
        if found.is_none() && path == want {
            found = text.map(str::to_string);
        }
    })
    .ok()?;
    found
}

/// One page of `ListObjectsV2`: the keys (still URL-encoded) with size and ETag.
#[derive(Debug, Default, PartialEq, Eq)]
struct Page {
    objects: Vec<(String, u64, String)>,
    /// The keys are URL-encoded (`<EncodingType>url`): a store may ignore the request for it.
    encoded: bool,
    truncated: bool,
    next: Option<String>,
}

fn parse_list(xml: &str) -> Result<Page, String> {
    let mut page = Page::default();
    let (mut key, mut size, mut etag) = (None, None, None);
    let mut root = None;
    let mut bad = None;
    xml_walk(xml, |path, text| {
        if root.is_none() {
            root = path.split('/').next().map(str::to_string);
        }
        match (path, text) {
            ("ListBucketResult/Contents/Key", Some(t)) => key = Some(t.to_string()),
            ("ListBucketResult/Contents/Size", Some(t)) => size = t.trim().parse::<u64>().ok(),
            ("ListBucketResult/Contents/ETag", Some(t)) => etag = Some(unquote(t)),
            ("ListBucketResult/Contents", None) => {
                match (key.take(), size.take(), etag.take()) {
                    (Some(k), Some(s), Some(e)) => page.objects.push((k, s, e)),
                    _ => bad = Some("an object without key, size or ETag"),
                }
            }
            ("ListBucketResult/IsTruncated", Some(t)) => page.truncated = t.trim() == "true",
            ("ListBucketResult/EncodingType", Some(t)) => page.encoded = t.trim() == "url",
            ("ListBucketResult/NextContinuationToken", Some(t)) => {
                page.next = Some(t.to_string())
            }
            _ => {}
        }
    })?;
    if root.as_deref() != Some("ListBucketResult") {
        return Err("not a ListObjectsV2 answer".into());
    }
    if let Some(bad) = bad {
        return Err(bad.into());
    }
    if page.truncated && page.next.as_deref().is_none_or(str::is_empty) {
        return Err("a cut listing without a continuation token".into());
    }
    Ok(page)
}

/// `"abc"` → `abc` (an ETag's quotes; some stores send it bare).
fn unquote(etag: &str) -> String {
    let etag = etag.trim();
    let etag = etag.strip_prefix("W/").unwrap_or(etag);
    etag.trim_matches('"').to_string()
}

fn etag_of(headers: &HeaderMap) -> Option<Tag> {
    headers
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .map(unquote)
        .filter(|e| !e.is_empty())
        .map(Tag)
}

/// The error of a non-2xx answer: 401 / 403 stop the target, 412 (and S3's 409
/// `ConditionalRequestConflict`) is a failed precondition, the rest names status and S3 code.
fn error_of(status: StatusCode, body: &str) -> BackendError {
    let code = xml_text(body, "Error/Code").unwrap_or_default();
    let message = match code.is_empty() {
        true => status.to_string(),
        false => format!("{status} {code}"),
    };
    match status {
        StatusCode::UNAUTHORIZED => BackendError::SignedOut(message),
        StatusCode::FORBIDDEN => BackendError::Forbidden(message),
        StatusCode::NOT_FOUND if code != "NoSuchBucket" => BackendError::NotFound,
        StatusCode::PRECONDITION_FAILED => BackendError::Precondition,
        StatusCode::CONFLICT if code == "ConditionalRequestConflict" => BackendError::Precondition,
        _ => BackendError::Other(message),
    }
}

/// The error a 200 answer may still hold (`CopyObject`, `CompleteMultipartUpload`).
fn error_in_body(body: &str) -> Option<BackendError> {
    let code = xml_text(body, "Error/Code")?;
    Some(match code.as_str() {
        "PreconditionFailed" | "ConditionalRequestConflict" => BackendError::Precondition,
        "AccessDenied" => BackendError::Forbidden(format!("403 {code}")),
        _ => BackendError::Other(code),
    })
}

/// At most `cap` bytes of the answer's body (more is cut: the caller compares the length).
async fn read_capped(mut response: reqwest::Response, cap: usize) -> BackendResult<Vec<u8>> {
    let mut out = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(other)? {
        let room = cap.saturating_sub(out.len());
        out.extend_from_slice(&chunk[..chunk.len().min(room)]);
        if out.len() >= cap {
            break;
        }
    }
    Ok(out)
}

/// The answer's body as text, within `ERROR_CAP`.
async fn small_text(response: reqwest::Response) -> BackendResult<String> {
    let bytes = read_capped(response, ERROR_CAP).await?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// A random hex suffix for the probe objects.
fn random_hex() -> String {
    let mut bytes = [0u8; 8];
    let _ = getrandom::fill(&mut bytes);
    hex(&bytes)
}

/// The conditional header of a write.
fn condition(put: Put<'_>) -> (&'static str, String) {
    match put {
        Put::Create => ("if-none-match", "*".to_string()),
        Put::Over(tag) => ("if-match", format!("\"{}\"", tag.0)),
    }
}

/// A request to the bucket: `key` an object key, else the bucket itself.
struct Req<'a> {
    method: Method,
    key: Option<&'a str>,
    query: Vec<(&'a str, String)>,
    headers: Vec<(&'static str, String)>,
    body: Vec<u8>,
}

impl<'a> Req<'a> {
    fn new(method: Method, key: Option<&'a str>) -> Self {
        Self {
            method,
            key,
            query: Vec::new(),
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    fn query(mut self, name: &'a str, value: impl Into<String>) -> Self {
        self.query.push((name, value.into()));
        self
    }

    fn header(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    fn body(mut self, body: Vec<u8>) -> Self {
        self.body = body;
        self
    }
}

impl S3 {
    fn key(&self, path: &str) -> String {
        format!("{}{path}", self.prefix)
    }

    /// Signs and sends `req`; any answer comes back, the caller reads its status.
    async fn send(&self, req: Req<'_>) -> BackendResult<reqwest::Response> {
        if self.creds.secret.is_empty() || self.creds.key_id.is_empty() {
            return Err(BackendError::SignedOut(
                "The access key is not set for this endpoint".into(),
            ));
        }
        let path = match req.key {
            Some(key) => format!("{}/{}", self.bucket_path, uri_encode(key, true)),
            None if self.bucket_path.is_empty() => "/".to_string(),
            None => self.bucket_path.clone(),
        };
        let payload_hash = match req.body.is_empty() {
            true => EMPTY_SHA256.to_string(),
            false => sha256_hex(&req.body),
        };
        let amz_date = amz_now();
        let mut headers: Vec<(&str, &str)> = vec![
            ("host", &self.host),
            ("x-amz-content-sha256", &payload_hash),
            ("x-amz-date", &amz_date),
        ];
        headers.extend(req.headers.iter().map(|(k, v)| (*k, v.as_str())));
        let query: Vec<(&str, &str)> = req.query.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let auth = authorization(
            &self.creds,
            &Signing {
                method: req.method.as_str(),
                path: &path,
                query: &query,
                headers: &headers,
                payload_hash: &payload_hash,
                amz_date: &amz_date,
                service: "s3",
            },
        );
        let mut url = format!("{}://{}{path}", self.scheme, self.host);
        if !query.is_empty() {
            url.push('?');
            url.push_str(&canonical_query(&query));
        }
        let url = Url::parse(&url).map_err(other)?;
        let mut builder = self
            .http
            .request(req.method, url)
            .header("authorization", auth);
        for (name, value) in headers.iter().filter(|(k, _)| *k != "host") {
            builder = builder.header(*name, *value);
        }
        builder
            .body(req.body)
            .send()
            .await
            .map_err(|e| other(format!("The store does not answer: {e}")))
    }

    /// Sends `req` and turns any non-2xx answer into its error.
    async fn ok(&self, req: Req<'_>) -> BackendResult<reqwest::Response> {
        let response = self.send(req).await?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        // A redirect is never followed: the store wants another endpoint or region.
        let body = small_text(response).await.unwrap_or_default();
        Err(error_of(status, &body))
    }

    /// The object's current ETag, `None` when it is absent.
    async fn head(&self, key: &str) -> BackendResult<Option<Tag>> {
        match self.ok(Req::new(Method::HEAD, Some(key))).await {
            Ok(response) => Ok(Some(
                etag_of(response.headers()).unwrap_or_else(|| Tag(String::new())),
            )),
            Err(BackendError::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Without conditional writes: the object as `put` expects it, read just before the write.
    async fn check(&self, key: &str, put: Put<'_>) -> BackendResult<()> {
        match (put, self.head(key).await?) {
            (Put::Create, None) => Ok(()),
            (Put::Over(want), Some(now)) if &now == want => Ok(()),
            _ => Err(BackendError::Precondition),
        }
    }

    fn cond_put(&self) -> bool {
        self.detected.get().is_some_and(|d| d.put)
    }

    fn cache_key(&self) -> String {
        format!(
            "{}://{}{}\0{}\0{}",
            self.scheme, self.host, self.bucket_path, self.prefix, self.creds.key_id
        )
    }

    /// `detect` once per process and location (`fresh`: again, Test connection).
    async fn ensure_detected(&self, fresh: bool) -> BackendResult<Detected> {
        if let Some(d) = self.detected.get() {
            return Ok(*d);
        }
        let key = self.cache_key();
        let cached = detected_cache()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .copied();
        let found = match cached.filter(|_| !fresh) {
            Some(found) => found,
            None => {
                let found = self.detect().await?;
                detected_cache()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(key, found);
                found
            }
        };
        Ok(*self.detected.get_or_init(|| found))
    }

    /// Whether the store refuses a conditional write that must fail (412 / 409, or the error a
    /// 200 holds), takes it (2xx: it ignored the header), or rejects the header (another status).
    async fn refused(&self, req: Req<'_>) -> BackendResult<bool> {
        let response = self.send(req).await?;
        let status = response.status();
        let body = small_text(response).await.unwrap_or_default();
        match status {
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(error_of(status, &body)),
            StatusCode::PRECONDITION_FAILED | StatusCode::CONFLICT => Ok(true),
            s if s.is_success() => Ok(matches!(
                error_in_body(&body),
                Some(BackendError::Precondition)
            )),
            _ => Ok(false),
        }
    }

    /// Finds out which conditional requests the store honours, with two hidden objects.
    async fn detect(&self) -> BackendResult<Detected> {
        let a = self.key(&format!(".fluffmind-probe-{}", random_hex()));
        let b = self.key(&format!(".fluffmind-probe-{}", random_hex()));
        let probe = || b"fluffmind probe\n".to_vec();
        self.ok(Req::new(Method::PUT, Some(&a)).body(probe()))
            .await?;
        let found = async {
            let create_only = self
                .refused(
                    Req::new(Method::PUT, Some(&a))
                        .header("if-none-match", "*")
                        .body(probe()),
                )
                .await?;
            let if_match = self
                .refused(
                    Req::new(Method::PUT, Some(&a))
                        .header("if-match", "\"fluffmind-no-such-version\"")
                        .body(probe()),
                )
                .await?;
            let put = create_only && if_match;
            let mut copy = false;
            if put {
                self.ok(Req::new(Method::PUT, Some(&b)).body(probe()))
                    .await?;
                copy = self
                    .refused(
                        Req::new(Method::PUT, Some(&a))
                            .header("x-amz-copy-source", self.copy_source(&b))
                            .header("if-none-match", "*"),
                    )
                    .await?;
            }
            Ok(Detected { put, copy })
        }
        .await;
        for key in [&a, &b] {
            let _ = self.send(Req::new(Method::DELETE, Some(key))).await;
        }
        found
    }

    fn copy_source(&self, key: &str) -> String {
        format!("/{}/{}", self.bucket, uri_encode(key, true))
    }

    async fn list_all(&self) -> BackendResult<Vec<RemoteEntry>> {
        let mut entries = Vec::new();
        let mut token: Option<String> = None;
        loop {
            let mut req = Req::new(Method::GET, None)
                .query("list-type", "2")
                .query("encoding-type", "url");
            if !self.prefix.is_empty() {
                req = req.query("prefix", self.prefix.clone());
            }
            if let Some(token) = &token {
                req = req.query("continuation-token", token.clone());
            }
            let response = self.ok(req).await?;
            let bytes = read_capped(response, PAGE_CAP + 1).await?;
            if bytes.len() > PAGE_CAP {
                return Err(other("A listing page is too large"));
            }
            let text = String::from_utf8(bytes).map_err(|_| other("A listing page is not UTF-8"))?;
            let page = parse_list(&text).map_err(|e| other(format!("A listing page: {e}")))?;
            for (key, size, etag) in page.objects {
                let key = match page.encoded {
                    true => url_decode(&key).ok_or_else(|| other("A listed key is not UTF-8"))?,
                    false => key,
                };
                // A folder marker (`a/`) is no file; a key outside the prefix is not ours.
                let Some(path) = key.strip_prefix(&self.prefix) else {
                    continue;
                };
                if path.is_empty() || path.ends_with('/') {
                    continue;
                }
                entries.push(RemoteEntry {
                    path: path.to_string(),
                    size,
                    tag: Tag(etag),
                });
            }
            if !page.truncated {
                return Ok(entries);
            }
            if page.next == token {
                return Err(other("The listing does not move on"));
            }
            token = page.next;
        }
    }

    async fn put_object(&self, path: &str, body: Vec<u8>, put: Put<'_>) -> BackendResult<Tag> {
        let key = self.key(path);
        let multipart = body.len() > MULTIPART_ABOVE;
        // A multipart upload is checked first too: not every store honours a conditional
        // `CompleteMultipartUpload` the way it does a `PutObject`.
        if !self.cond_put() || multipart {
            self.check(&key, put).await?;
        }
        let mut req = Req::new(Method::PUT, Some(&key));
        if self.cond_put() {
            let (name, value) = condition(put);
            req = req.header(name, value);
        }
        if multipart {
            return self.multipart(&key, body, req.headers).await;
        }
        let response = self.ok(req.body(body)).await?;
        match etag_of(response.headers()) {
            Some(tag) => Ok(tag),
            None => self.head(&key).await?.ok_or(BackendError::NotFound),
        }
    }

    /// `CreateMultipartUpload`, parts of `PART_SIZE`, `CompleteMultipartUpload` with `headers`
    /// (the precondition); aborted on any failure, so no part is left billed.
    async fn multipart(
        &self,
        key: &str,
        body: Vec<u8>,
        headers: Vec<(&'static str, String)>,
    ) -> BackendResult<Tag> {
        let response = self
            .ok(Req::new(Method::POST, Some(key)).query("uploads", ""))
            .await?;
        let text = small_text(response).await?;
        let upload = xml_text(&text, "InitiateMultipartUploadResult/UploadId")
            .filter(|id| !id.is_empty())
            .ok_or_else(|| other("The store gave no upload id"))?;
        let done = async {
            let mut parts = String::new();
            for (i, chunk) in body.chunks(PART_SIZE).enumerate() {
                let number = (i + 1).to_string();
                let response = self
                    .ok(Req::new(Method::PUT, Some(key))
                        .query("partNumber", number.clone())
                        .query("uploadId", upload.clone())
                        .body(chunk.to_vec()))
                    .await?;
                let etag = etag_of(response.headers()).ok_or_else(|| other("A part has no ETag"))?;
                parts.push_str(&format!(
                    "<Part><PartNumber>{number}</PartNumber><ETag>\"{}\"</ETag></Part>",
                    quick_xml::escape::escape(etag.0.as_str())
                ));
            }
            let mut req = Req::new(Method::POST, Some(key))
                .query("uploadId", upload.clone())
                .body(format!("<CompleteMultipartUpload>{parts}</CompleteMultipartUpload>").into_bytes());
            req.headers = headers;
            let response = self.ok(req).await?;
            let text = small_text(response).await?;
            if let Some(error) = error_in_body(&text) {
                return Err(error);
            }
            match xml_text(&text, "CompleteMultipartUploadResult/ETag") {
                Some(etag) => Ok(Tag(unquote(&etag))),
                None => self.head(key).await?.ok_or(BackendError::NotFound),
            }
        }
        .await;
        if done.is_err() {
            let abort = Req::new(Method::DELETE, Some(key)).query("uploadId", upload);
            let _ = self.send(abort).await;
        }
        done
    }
}

impl SyncBackend for S3 {
    fn caps(&self) -> Caps {
        Caps {
            rename: self.detected.get().is_some_and(|d| d.put && d.copy),
        }
    }

    fn list(&self) -> BoxFuture<'_, Vec<RemoteEntry>> {
        Box::pin(async move {
            self.ensure_detected(false).await?;
            self.list_all().await
        })
    }

    fn get<'a>(&'a self, path: &'a str) -> BoxFuture<'a, Vec<u8>> {
        Box::pin(async move {
            let response = self.ok(Req::new(Method::GET, Some(&self.key(path)))).await?;
            // One byte over the cap is enough for the engine to skip it as too large.
            read_capped(response, PULL_CAP as usize + 1).await
        })
    }

    fn put<'a>(&'a self, path: &'a str, body: Vec<u8>, put: Put<'a>) -> BoxFuture<'a, Tag> {
        Box::pin(self.put_object(path, body, put))
    }

    fn delete<'a>(&'a self, path: &'a str, if_match: Option<&'a Tag>) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            let key = self.key(path);
            // shortcut: S3 conditional deletes are too new to rely on; the version is read just
            // before the delete (a change in between is lost there: upgrade once providers agree).
            match (if_match, self.head(&key).await?) {
                (_, None) => return Err(BackendError::NotFound),
                (Some(want), Some(now)) if &now != want => return Err(BackendError::Precondition),
                _ => {}
            }
            self.ok(Req::new(Method::DELETE, Some(&key))).await?;
            Ok(())
        })
    }

    fn rename<'a>(&'a self, from: &'a str, to: &'a str) -> BoxFuture<'a, Tag> {
        Box::pin(async move {
            if !self.caps().rename {
                return Err(BackendError::Unsupported);
            }
            let (from, to) = (self.key(from), self.key(to));
            let copy = Req::new(Method::PUT, Some(&to))
                .header("x-amz-copy-source", self.copy_source(&from))
                .header("if-none-match", "*");
            let response = match self.ok(copy).await {
                Err(BackendError::Precondition) => return Err(BackendError::Exists),
                other => other?,
            };
            let text = small_text(response).await?;
            match error_in_body(&text) {
                Some(BackendError::Precondition) => return Err(BackendError::Exists),
                Some(e) => return Err(e),
                None => {}
            }
            let tag = match xml_text(&text, "CopyObjectResult/ETag") {
                Some(etag) => Tag(unquote(&etag)),
                None => self.head(&to).await?.ok_or(BackendError::NotFound)?,
            };
            self.ok(Req::new(Method::DELETE, Some(&from))).await?;
            Ok(tag)
        })
    }

    fn probe(&self) -> BoxFuture<'_, ()> {
        Box::pin(async move {
            self.ok(Req::new(Method::GET, None)
                .query("list-type", "2")
                .query("max-keys", "1"))
                .await?;
            self.ensure_detected(true).await.map(|_| ())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aws_example() -> Creds {
        Creds {
            key_id: "AKIAIOSFODNN7EXAMPLE".into(),
            secret: Zeroizing::new("wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".into()),
            region: "us-east-1".into(),
        }
    }

    fn signature(auth: &str) -> &str {
        auth.rsplit_once("Signature=").unwrap().1
    }

    // The S3 examples of AWS's "Signature Calculations for the Authorization Header" page.
    #[test]
    fn sigv4_matches_the_s3_examples() {
        let creds = aws_example();
        let host = "examplebucket.s3.amazonaws.com";
        let date = "20130524T000000Z";
        let get = authorization(
            &creds,
            &Signing {
                method: "GET",
                path: "/test.txt",
                query: &[],
                headers: &[
                    ("Host", host),
                    ("Range", "bytes=0-9"),
                    ("x-amz-content-sha256", EMPTY_SHA256),
                    ("x-amz-date", date),
                ],
                payload_hash: EMPTY_SHA256,
                amz_date: date,
                service: "s3",
            },
        );
        assert_eq!(
            get,
            "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request, SignedHeaders=host;range;x-amz-content-sha256;x-amz-date, Signature=f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41"
        );

        let body = "Welcome to Amazon S3.";
        let hash = sha256_hex(body.as_bytes());
        assert_eq!(
            hash,
            "44ce7dd67c959e0d3524ffac1771dfbba87d2b6b4b4e99e42034a8b803f8b072"
        );
        let put = authorization(
            &creds,
            &Signing {
                method: "PUT",
                path: &format!("/{}", uri_encode("test$file.text", true)),
                query: &[],
                headers: &[
                    ("Date", "Fri, 24 May 2013 00:00:00 GMT"),
                    ("Host", host),
                    ("x-amz-date", date),
                    ("x-amz-storage-class", "REDUCED_REDUNDANCY"),
                    ("x-amz-content-sha256", &hash),
                ],
                payload_hash: &hash,
                amz_date: date,
                service: "s3",
            },
        );
        assert_eq!(
            signature(&put),
            "98ad721746da40c64f1a55b78f14c238d841ea1380cd77a1b5971af0ece108bd"
        );

        let bucket_get = |query: &[(&str, &str)]| {
            authorization(
                &creds,
                &Signing {
                    method: "GET",
                    path: "/",
                    query,
                    headers: &[
                        ("Host", host),
                        ("x-amz-content-sha256", EMPTY_SHA256),
                        ("x-amz-date", date),
                    ],
                    payload_hash: EMPTY_SHA256,
                    amz_date: date,
                    service: "s3",
                },
            )
        };
        assert_eq!(
            signature(&bucket_get(&[("lifecycle", "")])),
            "fea454ca298b7da1c68078a5d1bdbfbbe0d65c699e0f91ac7a200a0136783543"
        );
        assert_eq!(
            signature(&bucket_get(&[("prefix", "J"), ("max-keys", "2")])),
            "34b48302e7b5fa45bde8084f4b7868a86f0a534bc59db6670ed5711ef69dc6f7"
        );
    }

    // `get-vanilla` of AWS's SigV4 test suite (service `service`, no payload header).
    #[test]
    fn sigv4_matches_the_test_suite() {
        let creds = Creds {
            key_id: "AKIDEXAMPLE".into(),
            secret: Zeroizing::new("wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY".into()),
            region: "us-east-1".into(),
        };
        let auth = authorization(
            &creds,
            &Signing {
                method: "GET",
                path: "/",
                query: &[],
                headers: &[
                    ("Host", "example.amazonaws.com"),
                    ("X-Amz-Date", "20150830T123600Z"),
                ],
                payload_hash: EMPTY_SHA256,
                amz_date: "20150830T123600Z",
                service: "service",
            },
        );
        assert_eq!(
            auth,
            "AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20150830/us-east-1/service/aws4_request, SignedHeaders=host;x-amz-date, Signature=5fa00fa31553b73ebf1942676e86291e8372ff2a2260956d9b8aae1d763fbf31"
        );
    }

    #[test]
    fn a_listing_page_reads_keys_tokens_and_entities() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<ListBucketResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/">
  <Name>b</Name><Prefix>notes/</Prefix><KeyCount>2</KeyCount><MaxKeys>1000</MaxKeys>
  <EncodingType>url</EncodingType><IsTruncated>true</IsTruncated>
  <NextContinuationToken>1ueGcxLPRx1Tr/XYExHnhbYLgveDs2J/wm36Hy4vbOwM=</NextContinuationToken>
  <Contents><Key>notes/a+b%26c%2B.md</Key><LastModified>2026-12-14T10:00:00.000Z</LastModified>
    <ETag>&quot;9b2cf535f27731c974343645a3985328&quot;</ETag><Size>12</Size>
    <StorageClass>STANDARD</StorageClass></Contents>
  <Contents><Key>notes/dir/%C3%A9t%C3%A9.md</Key><Size>3</Size>
    <ETag>"d41d8cd98f00b204e9800998ecf8427e-2"</ETag></Contents>
</ListBucketResult>"#;
        let page = parse_list(xml).unwrap();
        assert!(page.truncated && page.encoded);
        assert_eq!(
            page.next.as_deref(),
            Some("1ueGcxLPRx1Tr/XYExHnhbYLgveDs2J/wm36Hy4vbOwM=")
        );
        assert_eq!(
            page.objects,
            [
                (
                    "notes/a+b%26c%2B.md".to_string(),
                    12,
                    "9b2cf535f27731c974343645a3985328".to_string()
                ),
                (
                    "notes/dir/%C3%A9t%C3%A9.md".to_string(),
                    3,
                    "d41d8cd98f00b204e9800998ecf8427e-2".to_string()
                ),
            ]
        );
        assert_eq!(url_decode(&page.objects[0].0).unwrap(), "notes/a b&c+.md");
        assert_eq!(url_decode(&page.objects[1].0).unwrap(), "notes/dir/été.md");
        assert_eq!(url_decode("bad%ff"), None);
        assert_eq!(url_decode("cut%4"), None);

        let last = "<ListBucketResult><IsTruncated>false</IsTruncated></ListBucketResult>";
        assert_eq!(parse_list(last).unwrap(), Page::default());
    }

    #[test]
    fn a_broken_listing_page_is_refused() {
        // Cut, an error document, a cut page without a token, an object missing its size.
        assert!(parse_list("<ListBucketResult><Contents><Key>a</Key>").is_err());
        assert!(parse_list("<Error><Code>InternalError</Code></Error>").is_err());
        assert!(parse_list("<ListBucketResult><IsTruncated>true</IsTruncated></ListBucketResult>").is_err());
        assert!(parse_list(
            "<ListBucketResult><Contents><Key>a</Key><ETag>x</ETag></Contents></ListBucketResult>"
        )
        .is_err());
    }

    #[test]
    fn errors_map_to_what_the_engine_does() {
        let body = "<Error><Code>SignatureDoesNotMatch</Code><Message>no</Message></Error>";
        assert_eq!(
            error_of(StatusCode::FORBIDDEN, body),
            BackendError::Forbidden("403 Forbidden SignatureDoesNotMatch".into())
        );
        assert_eq!(
            error_of(StatusCode::PRECONDITION_FAILED, ""),
            BackendError::Precondition
        );
        let conflict = "<Error><Code>ConditionalRequestConflict</Code></Error>";
        assert_eq!(
            error_of(StatusCode::CONFLICT, conflict),
            BackendError::Precondition
        );
        assert_eq!(error_of(StatusCode::NOT_FOUND, ""), BackendError::NotFound);
        let bucket = "<Error><Code>NoSuchBucket</Code></Error>";
        assert!(matches!(
            error_of(StatusCode::NOT_FOUND, bucket),
            BackendError::Other(_)
        ));
        assert_eq!(
            error_in_body("<Error><Code>PreconditionFailed</Code></Error>"),
            Some(BackendError::Precondition)
        );
        assert_eq!(error_in_body("<CopyObjectResult/>"), None);
    }

    #[test]
    fn every_string_of_the_module_is_translated() {
        for json in [
            include_str!("../../../../apps/web/i18n/en.json"),
            include_str!("../../../../apps/web/i18n/fr.json"),
        ] {
            let messages: serde_json::Value = serde_json::from_str(json).unwrap();
            let has = |key: &str| {
                key.split('.')
                    .try_fold(&messages, |v, k| v.get(k))
                    .is_some_and(|v| v.as_str().is_some_and(|s| !s.is_empty()))
            };
            let keys = MODULE
                .schema
                .iter()
                .flat_map(|f| std::iter::once(f.label).chain(f.help))
                .chain(["modules.s3.name", "modules.s3.description"]);
            for key in keys {
                assert!(has(key), "{key} is missing");
            }
        }
    }

    #[test]
    fn settings_are_checked() {
        let url = |u: &str| Url::parse(u).unwrap();
        assert!(check_endpoint(&url("https://s3.example.com")).is_ok());
        assert!(check_endpoint(&url("http://127.0.0.1:9000/")).is_ok());
        assert!(check_endpoint(&url("https://s3.example.com/bucket")).is_err());
        assert!(check_endpoint(&url("https://u:p@s3.example.com")).is_err());
        assert!(check_endpoint(&url("ftp://s3.example.com")).is_err());
        assert!(check_bucket("my-notes.2026", false).is_ok());
        assert!(check_bucket("My_Notes", false).is_err());
        assert!(check_bucket("My_Notes", true).is_ok());
        assert!(check_bucket("a/b", true).is_err());
        assert_eq!(normalize_prefix(" /vaults/notes/ ").unwrap(), "vaults/notes/");
        assert_eq!(normalize_prefix("").unwrap(), "");
        assert!(normalize_prefix("a/../b").is_err());
        assert!(normalize_prefix("a//b").is_err());
        assert_eq!(uri_encode("a b/é~", true), "a%20b/%C3%A9~");
        assert_eq!(uri_encode("a/b", false), "a%2Fb");
        assert_eq!(unquote("W/\"abc\""), "abc");
    }
}
