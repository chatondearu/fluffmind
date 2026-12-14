//! Sync targets (ADR-031 § 2–3, PRD-050): one engine backs a vault up to, or syncs it two ways
//! with, any `SyncBackend`. A backend is a built-in module (`modules.rs`): its target runs only
//! while the module is on for the instance and the vault.
//!
//! - `plan.rs`: the pure three-way planner;
//! - `engine.rs`: one run (list both sides, plan, guards, apply through the vault's sync write
//!   path, record `sync_state`);
//! - `schedule.rs`: when targets run (start, interval, after local writes, Sync now, backoff);
//! - `store.rs`: `sync_state`, `sync_run` and `sync_credential` in `fluffmind.db`;
//! - `api.rs`: `/api/vaults/{vault}/sync/targets…` and `…/sync/key`;
//! - `crypt.rs`: `age` encryption of a target (`encrypt = true`), the vault's identity;
//! - `s3.rs`: the `s3` module (SigV4, `ListObjectsV2`, conditional writes, multipart);
//! - `webdav.rs`: the `webdav` module (PROPFIND, conditional writes, `MOVE`);
//! - `folder.rs`: the test backend over a local folder (tests only, never in `BACKENDS`).

pub(crate) mod api;
pub(crate) mod crypt;
pub(crate) mod engine;
pub(crate) mod folder;
pub(crate) mod net;
pub(crate) mod plan;
pub(crate) mod s3;
pub(crate) mod schedule;
pub(crate) mod store;
pub(crate) mod webdav;

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;

use serde_json::Value;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::config::SyncTarget;
use crate::modules::{FieldType, ModuleSpec};

/// A remote file's version as the backend reports it (ETag, else `Last-Modified` + size): opaque,
/// only ever compared for equality (PRD-050 § Change detection).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Tag(pub String);

/// One file of a remote listing; `path` is relative to the target's location, `/`-separated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteEntry {
    pub path: String,
    pub size: u64,
    pub tag: Tag,
}

/// What a backend can do.
#[derive(Clone, Copy, Debug, Default)]
pub struct Caps {
    /// `rename` moves without ever replacing an existing destination (ADR-031 § 2.1).
    pub rename: bool,
}

/// A backend call that failed.
#[derive(Debug, PartialEq, Eq)]
pub enum BackendError {
    /// The backend cannot do this (a `rename` that could replace its destination).
    Unsupported,
    NotFound,
    /// A precondition that no longer holds: the file changed there since the listing, or a
    /// create-only write found a file (another device's, or a case-insensitive name twin).
    Precondition,
    /// A `rename` destination that exists.
    Exists,
    /// 401: the credentials are wrong or missing; the target stops until they change.
    SignedOut(String),
    /// 403.
    Forbidden(String),
    /// A `get` body over the caller's cap: never cut short (a cut file would read as corrupt).
    TooLarge,
    Other(String),
}

impl std::fmt::Display for BackendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsupported => write!(f, "not supported by this backend"),
            Self::NotFound => write!(f, "not found"),
            Self::Precondition => write!(f, "changed on the remote during the run"),
            Self::Exists => write!(f, "already exists on the remote"),
            Self::TooLarge => write!(f, "larger than the size limit"),
            Self::SignedOut(m) | Self::Forbidden(m) | Self::Other(m) => write!(f, "{m}"),
        }
    }
}

/// The precondition of every `put`: an upload never replaces a version the engine has not seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Put<'a> {
    /// Only where nothing is (WebDAV / S3 `If-None-Match: *`).
    Create,
    /// Only over this version (`If-Match`).
    Over(&'a Tag),
}

pub type BackendResult<T> = Result<T, BackendError>;
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = BackendResult<T>> + Send + 'a>>;

/// A sync backend (ADR-031 § 2.1): lists, reads, writes, deletes and maybe moves files under
/// its target's location. `list` must fail when any part of the listing fails (a folder, a
/// page): a partial listing would read as remote deletes.
// shortcut: bodies are whole byte buffers, so pulls and pushes are capped at 25 MiB (skipped and
// listed above; hashing is streamed); a streamed body comes with the first backend that needs
// multipart uploads (S3, sync-3).
pub trait SyncBackend: Send + Sync {
    fn caps(&self) -> Caps;
    fn list(&self) -> BoxFuture<'_, Vec<RemoteEntry>>;
    /// The bytes at `path`, at most `cap` of them (else `TooLarge`, never a cut body).
    fn get<'a>(&'a self, path: &'a str, cap: u64) -> BoxFuture<'a, Vec<u8>>;
    /// Writes `body` at `path` under `put`'s precondition (else `Precondition`). Answers the new
    /// tag.
    fn put<'a>(&'a self, path: &'a str, body: Vec<u8>, put: Put<'a>) -> BoxFuture<'a, Tag>;
    fn delete<'a>(&'a self, path: &'a str, if_match: Option<&'a Tag>) -> BoxFuture<'a, ()>;
    /// Moves `from` to `to`, never over an existing `to` (`Exists`), or `Unsupported`.
    fn rename<'a>(&'a self, from: &'a str, to: &'a str) -> BoxFuture<'a, Tag>;
    /// Reachable and signed in ("Test connection").
    fn probe(&self) -> BoxFuture<'_, ()>;
}

/// A target's settings as its backend gets them: the non-secret fields of `fluffmind.toml` as
/// strings, the secrets stored for the target's current origin only, and where it may connect
/// (a network backend builds its client with `net::client(&settings.net, …)`).
#[derive(Default)]
pub struct Settings {
    pub values: BTreeMap<String, String>,
    pub secrets: BTreeMap<String, Zeroizing<String>>,
    pub net: net::Rule,
}

impl Settings {
    pub fn value(&self, name: &str) -> Option<&str> {
        self.values.get(name).map(String::as_str)
    }

    pub fn secret(&self, name: &str) -> Option<&str> {
        self.secrets.get(name).map(|s| s.as_str())
    }
}

/// The registry entry of a sync backend: its module (id = the target's `kind`) and how to build
/// one for a target.
pub struct BackendSpec {
    pub module: &'static ModuleSpec,
    pub build: fn(&Settings) -> Result<Box<dyn SyncBackend>, String>,
}

/// The sync backends of the shipped binary.
pub const BACKENDS: &[&BackendSpec] = &[&webdav::BACKEND, &s3::BACKEND];

/// A setting as a string for the backend (`fluffmind.toml` keeps strings, integers, booleans).
fn as_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// The origin (`scheme://host:port`) a target's secrets are bound to (ADR-031 § 3): that of its
/// first `url` field; `""` for a backend without one.
pub fn origin(spec: &ModuleSpec, settings: &BTreeMap<String, Value>) -> String {
    spec.schema
        .iter()
        .filter(|f| f.kind == FieldType::Url)
        .find_map(|f| settings.get(f.name))
        .and_then(|v| v.as_str())
        .and_then(|url| reqwest::Url::parse(url).ok())
        .map(|url| url.origin().ascii_serialization())
        .unwrap_or_default()
}

/// The fingerprint of a target's location (ADR-031 § 2.3): its kind, its `location` fields and
/// whether it encrypts (another set of remote names). `sync_state` is valid for one fingerprint
/// only.
pub fn fingerprint(spec: &ModuleSpec, target: &SyncTarget) -> String {
    let mut hasher = Sha256::new();
    hasher.update(target.kind.as_bytes());
    if target.encrypt {
        hasher.update(b"\0encrypt");
    }
    for field in spec.schema.iter().filter(|f| f.location) {
        let value = target.settings.get(field.name).map(as_text);
        hasher.update(format!("\0{}={value:?}", field.name).as_bytes());
    }
    format!("{:x}", hasher.finalize())
}

/// `text` with every secret value replaced: no secret in an answer or a log line.
pub fn redact(text: &str, settings: &Settings) -> String {
    settings
        .secrets
        .values()
        .filter(|s| !s.is_empty())
        .fold(text.to_string(), |text, secret| {
            text.replace(secret.as_str(), "•••")
        })
}

/// SHA-256 hex of a file's bytes: `sync_state.local_hash`.
pub fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// The settings a backend gets: the target's values, the stored secrets of its current origin
/// (`(field, value, origin)` rows), and its origin rule.
pub(crate) fn settings_for(
    spec: &ModuleSpec,
    target: &SyncTarget,
    stored: Vec<(String, String, String)>,
    net: net::Rule,
) -> Settings {
    let origin = origin(spec, &target.settings);
    Settings {
        net,
        values: target
            .settings
            .iter()
            .map(|(k, v)| (k.clone(), as_text(v)))
            .collect(),
        secrets: stored
            .into_iter()
            .filter(|(_, _, o)| *o == origin)
            .map(|(field, value, _)| (field, Zeroizing::new(value)))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SyncMode;

    fn target(settings: Value) -> SyncTarget {
        SyncTarget {
            id: "t".into(),
            kind: "folder".into(),
            mode: SyncMode::Sync,
            interval_minutes: 5,
            encrypt: false,
            settings: serde_json::from_value(settings).unwrap(),
        }
    }

    #[test]
    fn secrets_follow_their_origin_and_never_show() {
        let spec = &folder::MODULE;
        let a = target(serde_json::json!({ "folder": "/x", "url": "https://a.example/dav" }));
        assert_eq!(origin(spec, &a.settings), "https://a.example");
        let stored = vec![(
            "password".to_string(),
            "hunter22".to_string(),
            "https://a.example".to_string(),
        )];
        let settings = settings_for(spec, &a, stored.clone(), net::Rule::Open);
        assert_eq!(settings.secret("password"), Some("hunter22"));
        assert_eq!(
            redact("401 for hunter22 at a", &settings),
            "401 for ••• at a"
        );
        // Another port is another origin: the secret stays home.
        let b = target(serde_json::json!({ "folder": "/x", "url": "https://a.example:8443/dav" }));
        assert_eq!(
            settings_for(spec, &b, stored, net::Rule::Open).secret("password"),
            None
        );
    }

    #[test]
    fn the_fingerprint_follows_the_location_fields_only() {
        let spec = &folder::MODULE;
        let a = target(serde_json::json!({ "folder": "/x" }));
        let mut b = a.clone();
        b.mode = SyncMode::Backup;
        b.interval_minutes = 60;
        assert_eq!(fingerprint(spec, &a), fingerprint(spec, &b));
        let c = target(serde_json::json!({ "folder": "/y" }));
        assert_ne!(fingerprint(spec, &a), fingerprint(spec, &c));
        b.encrypt = true;
        assert_ne!(fingerprint(spec, &a), fingerprint(spec, &b));
    }
}
