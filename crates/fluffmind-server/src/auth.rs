//! Solo lock (PLAN-043 R4b): one owner unlocks the instance with a PIN (loopback only) or a
//! master password. The argon2id hash lives in `fluffmind.toml` (`[auth]`), sessions in
//! SQLite (`fluffmind.db`, same data dir). The gate (`server.rs`) asks for a session on
//! every route except `/health` and `/login`; an HTML request gets the lock page instead of
//! the app, so nothing of the vault or the SPA renders before unlock.
//!
//! `POST /login` `{ "secret": "…" }` → 200 + session cookie, 401 wrong secret, 429 while
//! locked out (`Retry-After`). `POST /logout` ends the session. `PUT /api/lock` (UI-9) sets
//! or changes the lock while running (`set_lock`).
//!
//! RS1: `{ "secret": "…", "device": "Laptop" }` → 200 `{ token, api, version }`, no cookie: a
//! device credential, sent back as `Authorization: Bearer fm_device_…` (the gate scopes it).

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use argon2::Argon2;
use axum::extract::{Path as UrlPath, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::config::CONFIG_FILE;
use crate::forward::client_ip;
use crate::fsio::{create_private_dir, tighten, touch_private, PRIVATE_DIR, PRIVATE_FILE};
use crate::server::{json_body, ApiError, AppState, Shared};

pub const DB_FILE: &str = "fluffmind.db";
const COOKIE: &str = "fm_session";
const SESSION_TTL: Duration = Duration::from_secs(30 * 24 * 3600);
/// PRD-043: a PIN has 6+ digits.
const MIN_PIN: usize = 6;
const MIN_PASSWORD: usize = 8;
pub(crate) const LOGIN_BODY_LIMIT: usize = 64 * 1024;

/// What unlocks the instance: `[auth] mode` in `fluffmind.toml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Secret {
    Pin,
    Password,
}

impl Secret {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pin => "pin",
            Self::Password => "password",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lock {
    pub secret: Secret,
    /// argon2id PHC string (`$argon2id$v=19$…`).
    pub hash: String,
    /// A PIN's digit count (`[auth] pin_length`, UI-9): the lock page shows that many fields.
    /// `None`: a password, a PIN longer than `MAX_PIN_FIELDS`, or one set before UI-9 (6
    /// fields; a longer PIN is pasted whole).
    pub pin_length: Option<usize>,
}

/// The most one-digit fields the lock page shows.
pub const MAX_PIN_FIELDS: usize = 12;

impl Lock {
    /// Checks `value` (`check_secret`) and hashes it.
    pub fn new(secret: Secret, value: &str) -> Result<Self, String> {
        check_secret(secret, value)?;
        Ok(Self {
            secret,
            hash: hash_secret(value)?,
            pin_length: (secret == Secret::Pin && value.len() <= MAX_PIN_FIELDS)
                .then_some(value.len()),
        })
    }
}

/// A PIN is 6+ ASCII digits; a password 8+ characters.
pub fn check_secret(secret: Secret, value: &str) -> Result<(), String> {
    match secret {
        Secret::Pin if value.len() < MIN_PIN || !value.bytes().all(|b| b.is_ascii_digit()) => Err(
            format!("A PIN must be at least {MIN_PIN} digits (0-9 only)"),
        ),
        Secret::Password if value.chars().count() < MIN_PASSWORD => Err(format!(
            "A password must be at least {MIN_PASSWORD} characters"
        )),
        _ => Ok(()),
    }
}

/// argon2id with the crate's defaults (OWASP minimum: 19 MiB, 2 passes) and a random salt.
pub fn hash_secret(value: &str) -> Result<String, String> {
    Argon2::default()
        .hash_password(value.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|e| format!("Cannot hash the secret: {e}"))
}

/// Only argon2id: a hand-edited `fluffmind.toml` must not downgrade the algorithm.
pub fn check_hash(hash: &str) -> Result<(), String> {
    match PasswordHash::new(hash) {
        Ok(parsed) if parsed.algorithm.as_str() == "argon2id" => Ok(()),
        _ => Err("[auth] hash must be an argon2id hash: run `fluffmind set-pin` or `fluffmind set-password`".into()),
    }
}

/// The output comparison inside `verify_password` is constant-time.
pub(crate) fn verify(hash: &str, value: &str) -> bool {
    Argon2::default()
        .verify_password(value.as_bytes(), hash)
        .is_ok()
}

pub(crate) fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Sessions are stored by the SHA-256 of their token: a copy of the database opens nothing.
pub(crate) fn token_key(token: &str) -> String {
    format!("{:x}", Sha256::digest(token.as_bytes()))
}

/// 32 random bytes as hex: a session or invitation token.
pub(crate) fn random_token() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

// --- SQLite store ---------------------------------------------------------------------------

/// Schema steps, applied in order once each (`schema_version`); never edit a shipped step.
/// Steps 2–8 are team mode (R5a, `team.rs`): a grant names a user or a team, never both;
/// invitations, like sessions, are stored by the SHA-256 of their token. Steps 10–11 are
/// per-user preferences (R5c, `prefs.rs`): a `NULL` user is the solo owner, as in `session`.
/// Steps 12–13 are agent access (R6, `agent.rs`): a vault listed in `agent_vault` accepts
/// tokens; a token is stored by its SHA-256 and dies with the account that issued it (`NULL`:
/// the solo owner). Step 14 is the set-password links of migrated accounts (R7, `migrate.rs`),
/// stored like invitations. Steps 15–19 let a member list and end their sessions (UI-9): a
/// random `public_id` names a session to the client (never its stored key), with the browser
/// that signed in and when it was last used (`last_seen_at`, refreshed at most every
/// `SEEN_EVERY`). Steps 20–21 are device credentials (RS1, ADR-025 § 3): a session of kind
/// `device` is a bearer token the local app of another machine holds, named by `label`.
/// Step 22 is the other side (RS2, `remote.rs`): the remote servers this instance signed in
/// to, each with its device credential **in plain** (it must be presented) and its last vault
/// list (id, name, role; never note content). Step 23: whether its last probe said its moves
/// rewrite links (`relink` of its `/health`, ADR-028 § 9). Step 24: whether it takes relayed
/// attachment uploads, moves and deletes (`attachmentWrites` of its `/health`, ADR-026 § 8).
/// Steps 25–27 are sync targets (ADR-031 § 2.3, § 3, `sync/store.rs`): per file, what both
/// sides looked like at the last sync; the last run of each target (with the fingerprint of the
/// location its state is valid for); secret settings **in plain**, with the origin they were
/// typed for. Step 28: the origin a target was last saved with, and whether an admin (the solo
/// owner) saved it: the rule its requests follow (ADR-031 § 3, `sync/net.rs`). Step 29: each
/// vault's `age` identity for encrypted targets, in plain like a credential (ADR-031 § 4). Step
/// 30: a target's remote copies in the form it had before encryption was turned on or off (T1a),
/// deleted once re-uploaded (`left_there`: changed there, left and listed). Steps 31–34 key those
/// rows by location too, so a change staged next to the copies left by the one before can be
/// undone without losing them. Steps 35–36: this data dir's random instance id, which a Git
/// writer marker names (ADR-034 § 5). Steps 40–41 are public page links (ADR-033,
/// `page_links.rs`): a link and its single-use view ids, both stored by the SHA-256 of their
/// secret; a link dies with the account that made it (`NULL`: the solo owner).
const MIGRATIONS: [&str; 41] = [
    "CREATE TABLE session (id TEXT PRIMARY KEY, created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL)",
    "CREATE TABLE user (id INTEGER PRIMARY KEY, email TEXT NOT NULL UNIQUE COLLATE NOCASE, name TEXT NOT NULL, hash TEXT, admin INTEGER NOT NULL DEFAULT 0, disabled INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL)",
    "CREATE TABLE team (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE)",
    "CREATE TABLE team_member (team_id INTEGER NOT NULL REFERENCES team(id) ON DELETE CASCADE, user_id INTEGER NOT NULL REFERENCES user(id) ON DELETE CASCADE, PRIMARY KEY (team_id, user_id))",
    "CREATE TABLE \"grant\" (vault TEXT NOT NULL, user_id INTEGER REFERENCES user(id) ON DELETE CASCADE, team_id INTEGER REFERENCES team(id) ON DELETE CASCADE, role TEXT NOT NULL CHECK (role IN ('read', 'write', 'owner')), CHECK ((user_id IS NULL) <> (team_id IS NULL)))",
    "CREATE UNIQUE INDEX grant_user ON \"grant\" (vault, user_id) WHERE user_id IS NOT NULL",
    "CREATE UNIQUE INDEX grant_team ON \"grant\" (vault, team_id) WHERE team_id IS NOT NULL",
    "CREATE TABLE invitation (id TEXT PRIMARY KEY, team_id INTEGER REFERENCES team(id) ON DELETE CASCADE, vault TEXT, role TEXT CHECK (role IN ('read', 'write', 'owner')), created_by INTEGER REFERENCES user(id) ON DELETE SET NULL, created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL, used_by INTEGER REFERENCES user(id) ON DELETE SET NULL, used_at INTEGER, CHECK (team_id IS NOT NULL OR vault IS NOT NULL), CHECK ((vault IS NULL) = (role IS NULL)))",
    // A solo session has no user; a team session dies with its user.
    "ALTER TABLE session ADD COLUMN user_id INTEGER REFERENCES user(id) ON DELETE CASCADE",
    "CREATE TABLE pref (user_id INTEGER REFERENCES user(id) ON DELETE CASCADE, vault TEXT NOT NULL, key TEXT NOT NULL, value TEXT NOT NULL)",
    "CREATE UNIQUE INDEX pref_key ON pref (IFNULL(user_id, 0), vault, key)",
    "CREATE TABLE agent_vault (vault TEXT PRIMARY KEY)",
    "CREATE TABLE agent_token (id TEXT PRIMARY KEY, vault TEXT NOT NULL, name TEXT NOT NULL, scope TEXT NOT NULL CHECK (scope IN ('read', 'write')), prefix TEXT NOT NULL, hash TEXT NOT NULL UNIQUE, created_by INTEGER REFERENCES user(id) ON DELETE CASCADE, created_at INTEGER NOT NULL, last_used_at INTEGER, revoked_at INTEGER)",
    "CREATE TABLE password_link (id TEXT PRIMARY KEY, user_id INTEGER NOT NULL REFERENCES user(id) ON DELETE CASCADE, expires_at INTEGER NOT NULL, used_at INTEGER)",
    "ALTER TABLE session ADD COLUMN public_id TEXT",
    "UPDATE session SET public_id = lower(hex(randomblob(16))) WHERE public_id IS NULL",
    "CREATE UNIQUE INDEX session_public ON session (public_id)",
    "ALTER TABLE session ADD COLUMN user_agent TEXT",
    "ALTER TABLE session ADD COLUMN last_seen_at INTEGER",
    "ALTER TABLE session ADD COLUMN kind TEXT NOT NULL DEFAULT 'browser' CHECK (kind IN ('browser', 'device'))",
    "ALTER TABLE session ADD COLUMN label TEXT",
    "CREATE TABLE remote (id TEXT PRIMARY KEY, name TEXT NOT NULL, origin TEXT NOT NULL UNIQUE, account TEXT, token TEXT, api INTEGER, status TEXT NOT NULL CHECK (status IN ('online', 'offline', 'signed-out', 'incompatible')), checked_at INTEGER, vaults TEXT NOT NULL DEFAULT '[]')",
    "ALTER TABLE remote ADD COLUMN relink INTEGER NOT NULL DEFAULT 0",
    "ALTER TABLE remote ADD COLUMN attachment_writes INTEGER NOT NULL DEFAULT 0",
    "CREATE TABLE sync_state (vault TEXT NOT NULL, target TEXT NOT NULL, path TEXT NOT NULL, local_hash TEXT NOT NULL, local_size INTEGER NOT NULL, local_mtime INTEGER NOT NULL, remote_tag TEXT NOT NULL, synced_at INTEGER NOT NULL, PRIMARY KEY (vault, target, path))",
    "CREATE TABLE sync_run (vault TEXT NOT NULL, target TEXT NOT NULL, status TEXT NOT NULL, summary TEXT NOT NULL DEFAULT '{}', error TEXT, finished_at INTEGER, location TEXT, conflicts TEXT NOT NULL DEFAULT '[]', PRIMARY KEY (vault, target))",
    "CREATE TABLE sync_credential (vault TEXT NOT NULL, target TEXT NOT NULL, field TEXT NOT NULL, value TEXT NOT NULL, origin TEXT NOT NULL, PRIMARY KEY (vault, target, field))",
    "CREATE TABLE sync_origin (vault TEXT NOT NULL, target TEXT NOT NULL, origin TEXT NOT NULL, admin INTEGER NOT NULL, PRIMARY KEY (vault, target))",
    "CREATE TABLE sync_key (vault TEXT PRIMARY KEY, identity TEXT NOT NULL, recipient TEXT NOT NULL, created_at INTEGER NOT NULL)",
    "CREATE TABLE sync_reform (vault TEXT NOT NULL, target TEXT NOT NULL, path TEXT NOT NULL, raw TEXT NOT NULL, tag TEXT NOT NULL, left_there INTEGER NOT NULL DEFAULT 0, location TEXT NOT NULL, PRIMARY KEY (vault, target, path))",
    "CREATE TABLE sync_reform_next (vault TEXT NOT NULL, target TEXT NOT NULL, path TEXT NOT NULL, raw TEXT NOT NULL, tag TEXT NOT NULL, left_there INTEGER NOT NULL DEFAULT 0, location TEXT NOT NULL, PRIMARY KEY (vault, target, location, path))",
    "INSERT INTO sync_reform_next SELECT vault, target, path, raw, tag, left_there, location FROM sync_reform",
    "DROP TABLE sync_reform",
    "ALTER TABLE sync_reform_next RENAME TO sync_reform",
    "CREATE TABLE instance (id TEXT NOT NULL)",
    "INSERT INTO instance (id) VALUES (lower(hex(randomblob(16))))",
    // Who snapshot commits name (PRD-053 Q1, G2): `NULL` user is the solo owner.
    "CREATE TABLE git_identity (user_id INTEGER REFERENCES user(id) ON DELETE CASCADE, name TEXT, email TEXT, pseudonym TEXT NOT NULL, pseudonym_email TEXT NOT NULL)",
    "CREATE UNIQUE INDEX git_identity_user ON git_identity (IFNULL(user_id, 0))",
    // Its last probe said it has note history and a trash (`history`, ADR-036 § 11).
    "ALTER TABLE remote ADD COLUMN history INTEGER NOT NULL DEFAULT 0",
    "CREATE TABLE page_link (id TEXT PRIMARY KEY, vault TEXT NOT NULL, root TEXT NOT NULL, path TEXT NOT NULL, token_key TEXT NOT NULL UNIQUE, created_by INTEGER REFERENCES user(id) ON DELETE CASCADE, created_at INTEGER NOT NULL, expires_at INTEGER)",
    "CREATE TABLE page_view (key TEXT PRIMARY KEY, link_id TEXT NOT NULL REFERENCES page_link(id) ON DELETE CASCADE, expires_at INTEGER NOT NULL)",
];

/// What a session row is: a browser's cookie, or a device credential (RS1), sent only as
/// `Authorization: Bearer fm_device_…`. One never opens the other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Browser,
    Device,
}

impl Kind {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Browser => "browser",
            Self::Device => "device",
        }
    }
}

/// Every device token starts with it: the gate tells a device credential from the core's
/// bearer and from agent tokens (`fm_agent_…`) by it.
pub(crate) const DEVICE_PREFIX: &str = "fm_device_";
/// A device credential ends after 90 days without use (PRD-045 Q4)…
pub(crate) const DEVICE_IDLE: i64 = 90 * 24 * 3600;
/// …and 1 year after its sign-in, whatever the use (Q7).
pub(crate) const DEVICE_LIFETIME: i64 = 365 * 24 * 3600;
/// The longest device name (`device` of `POST /login`).
const MAX_DEVICE_NAME: usize = 100;

/// The optional `device` of a login body: 1–100 characters, no control characters. `Ok(None)`
/// without one (a browser login).
pub(crate) fn device_name(body: &Value) -> Result<Option<String>, ApiError> {
    let Some(raw) = body.get("device") else {
        return Ok(None);
    };
    let name = raw.as_str().unwrap_or("").trim();
    if (1..=MAX_DEVICE_NAME).contains(&name.chars().count()) && !name.chars().any(char::is_control)
    {
        Ok(Some(name.to_string()))
    } else {
        Err(ApiError::bad_request(&format!(
            "\"device\" must have 1 to {MAX_DEVICE_NAME} characters"
        )))
    }
}

/// The device token of `Authorization: Bearer fm_device_…`, if any.
pub(crate) fn device_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split_once(' '))
        .filter(|(scheme, token)| {
            scheme.eq_ignore_ascii_case("bearer") && token.starts_with(DEVICE_PREFIX)
        })
        .map(|(_, token)| token.to_string())
}

/// Marks a live session used when `last_seen_at` is older than `SEEN_EVERY`; a device row's
/// idle expiry moves with it, never past `DEVICE_LIFETIME` from its sign-in. Only a list and
/// the idle expiry read it: a failed write costs nothing.
pub(crate) fn seen(conn: &Connection, key: &str, last_seen: Option<i64>, now: i64) {
    if last_seen.is_none_or(|seen| now - seen >= SEEN_EVERY) {
        let _ = conn.execute(
            "UPDATE session SET last_seen_at = ?2, expires_at = CASE kind \
             WHEN 'device' THEN MIN(?2 + ?3, created_at + ?4) ELSE expires_at END WHERE id = ?1",
            params![key, now, DEVICE_IDLE, DEVICE_LIFETIME],
        );
    }
}

/// How stale `session.last_seen_at` may get before a request refreshes it: no write per request.
pub(crate) const SEEN_EVERY: i64 = 300;
/// The longest `User-Agent` kept with a session.
const MAX_USER_AGENT: usize = 200;

/// The request's `User-Agent`, cut to `MAX_USER_AGENT` characters.
pub(crate) fn user_agent(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.chars().take(MAX_USER_AGENT).collect())
}

/// `fluffmind.db`. Queries are a few microseconds, so they run inline under the mutex.
pub struct Store(Mutex<Connection>);

impl Store {
    /// Creates the file (and the data dir) owner-only if needed and migrates it.
    pub fn open(data_dir: &Path) -> Result<Self, String> {
        let file = data_dir.join(DB_FILE);
        let fail = |e: &dyn std::fmt::Display| format!("{}: {e}", file.display());
        create_private_dir(data_dir).map_err(|e| fail(&e))?;
        touch_private(&file).map_err(|e| fail(&e))?;
        let mut conn = Connection::open(&file).map_err(|e| fail(&e))?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(|e| fail(&e))?;
        conn.pragma_update(None, "foreign_keys", "ON")
            .map_err(|e| fail(&e))?;
        // A deferred transaction that reads, then writes while another connection (the CLI next
        // to `serve`) is writing fails at once, "database is locked": SQLite's busy timeout only
        // covers taking the write lock first.
        conn.set_transaction_behavior(TransactionBehavior::Immediate);
        migrate(&mut conn).map_err(|e| fail(&e))?;
        Ok(Self(Mutex::new(conn)))
    }

    pub(crate) fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        // A panic while holding the lock leaves SQLite consistent (each call is one
        // statement or one transaction).
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The name of the device credential `token` (`Fluffmind-Via: device …`).
    pub(crate) fn device_label(&self, token: &str) -> String {
        self.conn()
            .query_row(
                "SELECT label FROM session WHERE id = ?1",
                [token_key(token)],
                |row| row.get::<_, Option<String>>(0),
            )
            .ok()
            .flatten()
            .unwrap_or_default()
    }

    /// This data dir's instance id, made once by the migration (ADR-034 § 5).
    pub(crate) fn instance_id(&self) -> Result<String, String> {
        self.conn()
            .query_row("SELECT id FROM instance LIMIT 1", [], |row| row.get(0))
            .map_err(|e| e.to_string())
    }

    /// A new session (`user` in team mode, none for the solo owner); also drops the expired
    /// ones. Returns the token for the cookie.
    pub fn create_session(&self, user: Option<i64>) -> Result<String, String> {
        self.create_session_from(user, None)
    }

    /// `create_session`, remembering the browser that signed in (`user_agent`).
    pub(crate) fn create_session_from(
        &self,
        user: Option<i64>,
        agent: Option<&str>,
    ) -> Result<String, String> {
        self.create_session_if(user, agent, None, |_| true)
            .map(|token| token.expect("the check always passes"))
    }

    /// `create_session_from` only while `still` holds, checked under the same lock as the
    /// insert: a login verified against a hash that a secret change replaced meanwhile gets
    /// no session (the change ends the sessions under this lock after writing the new hash).
    /// `Ok(None)` when `still` fails. With a `device` name it is a device credential (RS1):
    /// `fm_device_…`, idle expiry `DEVICE_IDLE`.
    pub(crate) fn create_session_if(
        &self,
        user: Option<i64>,
        agent: Option<&str>,
        device: Option<&str>,
        still: impl FnOnce(&Connection) -> bool,
    ) -> Result<Option<String>, String> {
        self.create_session_at(unix_now(), user, agent, device, still)
    }

    /// `create_session_if` at `now` (tests inject the clock).
    pub(crate) fn create_session_at(
        &self,
        now: i64,
        user: Option<i64>,
        agent: Option<&str>,
        device: Option<&str>,
        still: impl FnOnce(&Connection) -> bool,
    ) -> Result<Option<String>, String> {
        let (token, kind, ttl) = match device {
            Some(_) => (
                format!("{DEVICE_PREFIX}{}", random_token()?),
                Kind::Device,
                DEVICE_IDLE,
            ),
            None => (random_token()?, Kind::Browser, SESSION_TTL.as_secs() as i64),
        };
        // Its own random value: the client never sees anything derived from the token.
        let public_id = random_token()?[..32].to_string();
        let conn = self.conn();
        if !still(&conn) {
            return Ok(None);
        }
        conn.execute("DELETE FROM session WHERE expires_at <= ?1", [now])
            .map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO session (id, created_at, expires_at, user_id, public_id, user_agent, last_seen_at, kind, label) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?2, ?7, ?8)",
            params![
                token_key(&token),
                now,
                now + ttl,
                user,
                public_id,
                agent,
                kind.name(),
                device
            ],
        )
        .map_err(|e| e.to_string())?;
        Ok(Some(token))
    }

    /// A solo session; a team account's session never opens the solo lock (a database that
    /// switched modes). A database error counts as no session (fail closed).
    pub fn has_session(&self, token: &str) -> bool {
        self.solo_session(token, Kind::Browser).is_some()
    }

    /// The stored key of the live solo session of `kind` that `token` names, marked used.
    pub(crate) fn solo_session(&self, token: &str, kind: Kind) -> Option<String> {
        self.solo_session_at(token, kind, unix_now())
    }

    fn solo_session_at(&self, token: &str, kind: Kind, now: i64) -> Option<String> {
        let key = token_key(token);
        let conn = self.conn();
        let last_seen = conn
            .query_row(
                "SELECT last_seen_at FROM session \
                 WHERE id = ?1 AND expires_at > ?2 AND user_id IS NULL AND kind = ?3",
                params![key, now, kind.name()],
                |row| row.get::<_, Option<i64>>(0),
            )
            .optional()
            .ok()
            .flatten()?;
        seen(&conn, &key, last_seen, now);
        Some(key)
    }

    /// The session stored as `key` is still live (an event stream re-checks its own).
    pub(crate) fn live(&self, key: &str) -> bool {
        self.conn()
            .query_row(
                "SELECT 1 FROM session WHERE id = ?1 AND expires_at > ?2",
                params![key, unix_now()],
                |_| Ok(()),
            )
            .optional()
            .is_ok_and(|row| row.is_some())
    }

    /// Ends the session `token` names (a device's `POST /logout`).
    pub(crate) fn delete_device(&self, token: &str) {
        let _ = self.conn().execute(
            "DELETE FROM session WHERE id = ?1 AND kind = 'device'",
            [token_key(token)],
        );
    }

    /// The solo owner's device credentials, newest first: `{ id, label, createdAt,
    /// lastSeenAt }`, `id` the public id (Settings → Security, PRD-045 Q6).
    pub(crate) fn solo_devices(&self) -> Result<Vec<Value>, String> {
        let conn = self.conn();
        let mut statement = conn
            .prepare(
                "SELECT public_id, label, created_at, last_seen_at FROM session \
                 WHERE user_id IS NULL AND kind = 'device' AND expires_at > ?1 \
                 ORDER BY created_at DESC, rowid DESC",
            )
            .map_err(|e| e.to_string())?;
        let rows = statement
            .query_map([unix_now()], |row| {
                let created: i64 = row.get(2)?;
                Ok(json!({
                    "id": row.get::<_, Option<String>>(0)?,
                    "label": row.get::<_, Option<String>>(1)?,
                    "createdAt": crate::agent::iso(created),
                    "lastSeenAt": crate::agent::iso(row.get::<_, Option<i64>>(3)?.unwrap_or(created)),
                }))
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
    }

    /// Ends the solo owner's device credential named by its public id; `false` when none.
    pub(crate) fn end_solo_device(&self, public_id: &str) -> Result<bool, String> {
        self.conn()
            .execute(
                "DELETE FROM session WHERE public_id = ?1 AND user_id IS NULL AND kind = 'device'",
                [public_id],
            )
            .map(|n| n > 0)
            .map_err(|e| e.to_string())
    }

    pub fn delete_session(&self, token: &str) {
        let _ = self
            .conn()
            .execute("DELETE FROM session WHERE id = ?1", [token_key(token)]);
    }

    /// Every session ends: run when the PIN or password changes.
    pub fn revoke_all(&self) -> Result<(), String> {
        self.conn()
            .execute("DELETE FROM session", [])
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

/// Run on start: the data dir owner-only (0700) and the files holding the hash or the
/// sessions 0600, as `set-pin` and `Store::open` create them. Returns what it changed (an
/// older install, a copied folder).
pub fn tighten_data_dir(data_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut changed = Vec::new();
    let files = [CONFIG_FILE, DB_FILE, "fluffmind.db-wal", "fluffmind.db-shm"];
    let paths = std::iter::once((data_dir.to_path_buf(), PRIVATE_DIR))
        .chain(files.iter().map(|f| (data_dir.join(f), PRIVATE_FILE)));
    for (path, mode) in paths {
        if tighten(&path, mode).map_err(|e| format!("{}: {e}", path.display()))? {
            changed.push(path);
        }
    }
    Ok(changed)
}

fn migrate(conn: &mut Connection) -> rusqlite::Result<()> {
    let tx = conn.transaction()?;
    tx.execute(
        "CREATE TABLE IF NOT EXISTS schema_version (version INTEGER NOT NULL)",
        [],
    )?;
    let current: i64 = tx.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_version",
        [],
        |row| row.get(0),
    )?;
    for (step, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        tx.execute(sql, [])?;
        tx.execute(
            "INSERT INTO schema_version (version) VALUES (?1)",
            [step as i64 + 1],
        )?;
    }
    tx.commit()
}

// --- Failed-login limiter -------------------------------------------------------------------

/// Failures allowed before a lockout.
const FREE_TRIES: u32 = 5;
const FIRST_LOCKOUT: Duration = Duration::from_secs(30);
const MAX_LOCKOUT: Duration = Duration::from_secs(3600);
/// Bounds the memory a flood of client addresses can take.
const MAX_CLIENTS: usize = 10_000;
/// Solo: failures from all clients together within `GLOBAL_WINDOW` that pause every login
/// until the window clears: many addresses cannot add up to a fast guessing rate on the one
/// secret, and at most this many argon2id checks (19 MiB each) run per window.
pub const SOLO_GLOBAL_MAX: usize = 20;
const GLOBAL_WINDOW: Duration = Duration::from_secs(60);

#[derive(Default)]
struct Failures {
    count: u32,
    until: Option<Instant>,
    /// Length of the lockout that ends at `until`.
    delay: Duration,
}

/// After 5 failures in a row a key is locked out for 30 s, then each further failure
/// doubles it (up to 1 h); `global_max` failures from all keys in a minute pause everyone.
/// A success clears the key. One attempt may count against several keys (team mode: the
/// account and the client).
pub struct Limiter {
    clients: HashMap<String, Failures>,
    /// Times of the last failures from all keys (at most `global_max`).
    recent: VecDeque<Instant>,
    global_max: usize,
}

impl Default for Limiter {
    fn default() -> Self {
        Self::with_ceiling(SOLO_GLOBAL_MAX)
    }
}

impl Limiter {
    pub fn with_ceiling(global_max: usize) -> Self {
        Self {
            clients: HashMap::new(),
            recent: VecDeque::new(),
            global_max,
        }
    }

    /// How long `keys` must still wait, if one of them (or everyone) is locked out.
    pub fn wait(&self, keys: &[&str], now: Instant) -> Option<Duration> {
        let mine = keys
            .iter()
            .filter_map(|key| self.clients.get(*key).and_then(|f| f.until));
        let everyone = (self.recent.len() >= self.global_max)
            .then(|| self.recent.front().map(|oldest| *oldest + GLOBAL_WINDOW))
            .flatten();
        let until = mine.chain(everyone).max()?;
        (until > now).then(|| until - now)
    }

    /// Length of the longest running lockout of `keys` (not what is left of it).
    pub fn lockout(&self, keys: &[&str], now: Instant) -> Option<Duration> {
        keys.iter()
            .filter_map(|key| self.clients.get(*key))
            .filter(|f| f.until.is_some_and(|until| until > now))
            .map(|f| f.delay)
            .max()
    }

    /// Failures `keys` may still make before a lockout (the fewest of its keys).
    pub fn left(&self, keys: &[&str]) -> u32 {
        keys.iter()
            .map(|key| FREE_TRIES.saturating_sub(self.clients.get(*key).map_or(0, |f| f.count)))
            .min()
            .unwrap_or(FREE_TRIES)
    }

    /// Reserves one login attempt: `Err(wait)` while locked out, else it counts as a
    /// failure until `succeeded`. Counting before the argon2id check lets the check run
    /// outside the lock without parallel guesses slipping past the lockout.
    pub fn attempt(&mut self, keys: &[&str], now: Instant) -> Result<(), Duration> {
        match self.wait(keys, now) {
            Some(wait) => Err(wait),
            None => {
                self.failed(keys, now);
                Ok(())
            }
        }
    }

    pub fn failed(&mut self, keys: &[&str], now: Instant) {
        while self
            .recent
            .front()
            .is_some_and(|t| *t + GLOBAL_WINDOW <= now)
        {
            self.recent.pop_front();
        }
        if self.recent.len() >= self.global_max {
            self.recent.pop_front();
        }
        self.recent.push_back(now);
        for key in keys {
            if self.clients.len() >= MAX_CLIENTS && !self.clients.contains_key(*key) {
                self.clients
                    .retain(|_, f| f.until.is_some_and(|until| until > now));
            }
            let entry = self.clients.entry(key.to_string()).or_default();
            entry.count += 1;
            if entry.count >= FREE_TRIES {
                let doublings = (entry.count - FREE_TRIES).min(16);
                let delay = FIRST_LOCKOUT
                    .saturating_mul(1 << doublings)
                    .min(MAX_LOCKOUT);
                entry.until = Some(now + delay);
                entry.delay = delay;
            }
        }
    }

    /// The attempt `attempt` reserved was right: clears the keys and takes that one failure
    /// back from the global count.
    pub fn succeeded(&mut self, keys: &[&str]) {
        for key in keys {
            self.clients.remove(*key);
        }
        self.recent.pop_back();
    }
}

/// The limiter key of a password login: the client address, an IPv6 client by its /64
/// (one host usually owns the whole prefix and could rotate through it).
pub(crate) fn client_key(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => v4.to_string(),
            None => {
                let s = v6.segments();
                format!("{:x}:{:x}:{:x}:{:x}::/64", s[0], s[1], s[2], s[3])
            }
        },
    }
}

// --- HTTP -----------------------------------------------------------------------------------

/// The one owner of a solo instance (no accounts): its lock, if any, and its sessions. An
/// instance started without a lock has one too (its `fluffmind.db` holds the owner's
/// preferences), so the owner can lock it while it runs (`PUT /api/lock`, UI-9).
pub(crate) struct Solo {
    /// What unlocks the instance now; `None`: no lock (yet).
    secret: RwLock<Option<Secret>>,
    data_dir: PathBuf,
    pub(crate) store: Store,
    /// Never held across the argon2id check (`Limiter::attempt` reserves the try).
    limiter: Mutex<Limiter>,
    secure_cookie: bool,
}

impl Solo {
    pub(crate) fn new(
        secret: Option<Secret>,
        data_dir: &Path,
        secure_cookie: bool,
    ) -> Result<Self, String> {
        Ok(Self {
            secret: RwLock::new(secret),
            data_dir: data_dir.to_path_buf(),
            store: Store::open(data_dir)?,
            limiter: Default::default(),
            secure_cookie,
        })
    }

    pub(crate) fn secret(&self) -> Option<Secret> {
        *self.secret.read().unwrap_or_else(|e| e.into_inner())
    }

    fn limiter(&self) -> std::sync::MutexGuard<'_, Limiter> {
        self.limiter.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The hash in `fluffmind.toml` now, so `set-pin` / `set-password` apply without a
    /// restart. `None` (no login at all, fail closed) without a lock, after a switch between
    /// PIN and password made outside this server (the bind rules differ: restart), or when
    /// the file no longer reads.
    fn current_hash(&self) -> Option<String> {
        match (crate::config::load_lock(&self.data_dir), self.secret()) {
            (Ok(Some(lock)), Some(secret)) if lock.secret == secret => Some(lock.hash),
            _ => None,
        }
    }

    /// The lock page's prompt; `None` without a lock.
    pub(crate) fn prompt(&self) -> Option<Prompt> {
        Some(match self.secret()? {
            Secret::Pin => Prompt::Pin(self.pin_length()),
            Secret::Password => Prompt::Password,
        })
    }

    /// The PIN's digit count saved in `fluffmind.toml`, 6 when it says none.
    pub(crate) fn pin_length(&self) -> usize {
        crate::config::load_lock(&self.data_dir)
            .ok()
            .flatten()
            .and_then(|lock| lock.pin_length)
            .unwrap_or(MIN_PIN)
    }

    /// The stored key of the request's live session: its cookie, or its device credential
    /// when it sends one (`device`). `None` without a lock.
    pub(crate) fn session(&self, headers: &HeaderMap, device: Option<&str>) -> Option<String> {
        self.secret()?;
        match device {
            Some(token) => self.store.solo_session(token, Kind::Device),
            None => self
                .store
                .solo_session(&session_token(headers)?, Kind::Browser),
        }
    }

    /// The limiter key of a login (or a lock change) from this request: one shared key for a
    /// PIN (one owner, one machine), the client for a password (reachable from the network).
    fn login_key(&self, state: &AppState, parts: &axum::http::request::Parts) -> String {
        match self.secret() {
            Some(Secret::Pin) | None => "owner".to_string(),
            Some(Secret::Password) => {
                client_ip(state.forward.as_ref(), &parts.extensions, &parts.headers)
                    .map_or("unknown".into(), client_key)
            }
        }
    }

    /// Checks `value` against the current secret through the login limiter (the same
    /// counters as `/login`). The hash it matched, or the refusal to send.
    async fn check_current(&self, key: &str, value: String) -> Result<String, Box<Response>> {
        let keys = [key];
        if let Err(wait) = self.limiter().attempt(&keys, Instant::now()) {
            return Err(Box::new(locked_out(wait)));
        }
        let Some(hash) = self.current_hash() else {
            self.limiter().succeeded(&keys); // not a guess
            return Err(Box::new(
                ApiError::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "The lock changed kind or fluffmind.toml does not read: restart fluffmind",
                )
                .into_response(),
            ));
        };
        let checked = hash.clone();
        let ok = tokio::task::spawn_blocking(move || verify(&checked, &value))
            .await
            .unwrap_or(false);
        if !ok {
            return Err(Box::new(wrong_secret(
                &self.limiter(),
                &keys,
                "Wrong secret",
            )));
        }
        self.limiter().succeeded(&keys);
        Ok(hash)
    }

    /// A session for a login checked against `hash`, unless the secret changed meanwhile
    /// (`Store::create_session_if`): `None` then.
    fn session_while(&self, hash: &str, device: Option<&str>) -> Result<Option<String>, String> {
        self.store.create_session_if(None, None, device, |_| {
            self.current_hash().as_deref() == Some(hash)
        })
    }
}

/// `fm_session`: `HttpOnly; SameSite=Strict`, `Secure` off loopback.
pub(crate) fn session_cookie(token: &str, max_age: u64, secure: bool) -> HeaderValue {
    let secure = if secure { "; Secure" } else { "" };
    let value =
        format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={max_age}{secure}");
    HeaderValue::from_str(&value).expect("token and attributes are ASCII")
}

pub(crate) fn session_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))
        .filter(|token| !token.is_empty())
        .map(str::to_string)
}

pub(crate) fn routes() -> Router<Shared> {
    Router::new()
        .route("/login", get(page).post(login))
        .route("/logout", post(logout))
        .route("/api/devices", get(list_devices))
        .route("/api/devices/{id}", delete(end_device))
}

/// The solo owner's lock, when one is set.
fn solo(state: &Shared) -> Result<&Solo, ApiError> {
    state
        .solo
        .as_ref()
        .filter(|solo| solo.secret().is_some())
        .ok_or_else(|| ApiError::not_found("Not found"))
}

/// Without a lock there is nothing to unlock: the app.
async fn page(State(state): State<Shared>, headers: HeaderMap) -> Response {
    match state.solo.as_ref().and_then(Solo::prompt) {
        Some(prompt) => lock_page(prompt, &headers, StatusCode::OK),
        None => Redirect::to("/").into_response(),
    }
}

async fn read_body(body: axum::body::Body) -> Result<Value, ApiError> {
    let body = axum::body::to_bytes(body, LOGIN_BODY_LIMIT)
        .await
        .map_err(|_| ApiError::bad_request("Invalid body"))?;
    json_body(Ok(body))
}

fn secret_field(body: &Value, field: &str) -> Result<String, ApiError> {
    body.get(field)
        .and_then(|v| v.as_str())
        .filter(|v| !v.is_empty())
        .map(str::to_string)
        .ok_or_else(|| ApiError::bad_request(&format!("Body must include string \"{field}\"")))
}

async fn login(State(state): State<Shared>, request: Request) -> Result<Response, ApiError> {
    let solo = solo(&state)?;
    // A PIN guards one account on one machine: every client counts against the same
    // lockout. A password is reachable from the network: per client, so a stranger cannot
    // lock the owner out (the global ceiling still caps the total rate). Behind a proxy
    // listed in [forward_auth], the client it names (`client_ip`).
    let (parts, body) = request.into_parts();
    let key = solo.login_key(&state, &parts);
    let body = read_body(body).await?;
    let value = secret_field(&body, "secret")?;
    let device = device_name(&body)?;
    let hash = match solo.check_current(&key, value).await {
        Ok(hash) => hash,
        Err(refused) => return Ok(*refused),
    };
    match solo
        .session_while(&hash, device.as_deref())
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e))?
    {
        Some(token) if device.is_some() => Ok(device_signed_in(&token)),
        Some(token) => Ok(signed_in(&token, solo.secure_cookie)),
        None => Err(secret_changed()),
    }
}

/// A device login (RS1): `200 { token, api, version }` and no cookie. The token goes to the
/// local app's server, never to a browser.
pub(crate) fn device_signed_in(token: &str) -> Response {
    Json(json!({
        "token": token,
        "api": crate::server::REMOTE_API,
        "version": env!("CARGO_PKG_VERSION"),
    }))
    .into_response()
}

/// A login checked against a secret that changed before its session was made.
pub(crate) fn secret_changed() -> ApiError {
    ApiError::new(
        StatusCode::UNAUTHORIZED,
        "The secret changed while signing in: try again",
    )
}

/// `PUT /api/lock` `{ mode: "pin" | "password", secret, current? }` (UI-9): the solo owner
/// sets or changes the lock from Settings → Security, with the rules of `set-pin` /
/// `set-password` (a PIN only on a loopback bind). Changing a lock takes the current secret,
/// checked by the login limiter; a first lock takes none (an open instance is the owner's,
/// on loopback). Removing a lock is CLI-only. Every other session ends; the caller gets a
/// fresh one. Applies at once: the gate reads the lock of `Solo` on every request.
pub(crate) async fn set_lock(
    State(state): State<Shared>,
    request: Request,
) -> Result<Response, ApiError> {
    if state.team.is_some() || state.open_off_loopback() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "This instance has no solo lock to change here",
        ));
    }
    let solo = state
        .solo
        .as_ref()
        .ok_or_else(|| ApiError::not_found("No data dir: the lock needs fluffmind.db"))?;
    let (parts, body) = request.into_parts();
    let body = read_body(body).await?;
    let secret = match body.get("mode").and_then(Value::as_str) {
        Some("pin") => Secret::Pin,
        Some("password") => Secret::Password,
        _ => {
            return Err(ApiError::bad_request(
                "\"mode\" must be \"pin\" or \"password\"",
            ))
        }
    };
    let value = secret_field(&body, "secret")?;
    check_secret(secret, &value).map_err(|e| ApiError::bad_request(&e))?;
    if secret == Secret::Pin && !state.loopback() {
        return Err(ApiError::bad_request(
            "A PIN only locks a loopback instance: use a password",
        ));
    }
    // A lock `set-pin` wrote while this instance ran without one counts too (fail closed:
    // `check_current` then asks for a restart).
    let locked =
        solo.secret().is_some() || !matches!(crate::config::load_lock(&solo.data_dir), Ok(None));
    if locked {
        let current = secret_field(&body, "current")?;
        let key = solo.login_key(&state, &parts);
        if let Err(refused) = solo.check_current(&key, current).await {
            return Ok(*refused);
        }
    }
    let lock = tokio::task::spawn_blocking(move || Lock::new(secret, &value))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?
        .map_err(|e| ApiError::bad_request(&e))?;
    let server_error = |e: String| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e);
    {
        let _edit = state.config_edit();
        crate::config::save_lock_now(&solo.data_dir, &lock).map_err(server_error)?;
        *solo.secret.write().unwrap_or_else(|e| e.into_inner()) = Some(secret);
    }
    solo.store.revoke_all().map_err(server_error)?;
    let _ = state.revoked.send(());
    let token = solo.store.create_session(None).map_err(server_error)?;
    Ok(signed_in(&token, solo.secure_cookie))
}

/// 200 + the session cookie.
pub(crate) fn signed_in(token: &str, secure: bool) -> Response {
    (
        [(
            header::SET_COOKIE,
            session_cookie(token, SESSION_TTL.as_secs(), secure),
        )],
        Json(json!({ "ok": true })),
    )
        .into_response()
}

pub(crate) fn locked_out(wait: Duration) -> Response {
    let seconds = retry_seconds(wait);
    (
        StatusCode::TOO_MANY_REQUESTS,
        [(header::RETRY_AFTER, seconds.to_string())],
        Json(json!({ "error": "Too many attempts", "retryAfter": seconds })),
    )
        .into_response()
}

fn retry_seconds(wait: Duration) -> u64 {
    wait.as_secs() + 1
}

/// 401 for a wrong secret, with the tries left before a lockout (`attemptsLeft`) and, when
/// this try started one, its length (`retryAfter`): the lock page shows both (UI-8). The
/// whole length, not what is left once the check ran (argon2id can take a second), so the
/// page says the server's 30 s, 60 s, … and never ends before the server does.
pub(crate) fn wrong_secret(limiter: &Limiter, keys: &[&str], message: &str) -> Response {
    let now = Instant::now();
    let mut body = json!({ "error": message, "attemptsLeft": limiter.left(keys) });
    match (limiter.lockout(keys, now), limiter.wait(keys, now)) {
        (Some(lockout), _) => body["retryAfter"] = json!(lockout.as_secs()),
        (None, Some(wait)) => body["retryAfter"] = json!(retry_seconds(wait)),
        (None, None) => {}
    }
    (StatusCode::UNAUTHORIZED, Json(body)).into_response()
}

/// Reached only with a session (the gate).
async fn logout(State(state): State<Shared>, headers: HeaderMap) -> Result<Response, ApiError> {
    let solo = solo(&state)?;
    let response = signed_out(&solo.store, &headers, solo.secure_cookie);
    // Its open event streams end (no receiver is not an error).
    let _ = state.revoked.send(());
    Ok(response)
}

/// Ends the request's session and clears the cookie; a device credential (RS1) ends only
/// its own row, with no cookie to clear.
pub(crate) fn signed_out(store: &Store, headers: &HeaderMap, secure: bool) -> Response {
    if let Some(token) = device_token(headers) {
        store.delete_device(&token);
        return Json(json!({ "ok": true })).into_response();
    }
    if let Some(token) = session_token(headers) {
        store.delete_session(&token);
    }
    (
        [(header::SET_COOKIE, session_cookie("", 0, secure))],
        Json(json!({ "ok": true })),
    )
        .into_response()
}

/// `GET /api/devices` (PRD-045 Q6): the solo owner's device credentials, so one laptop can be
/// signed out without changing the lock.
async fn list_devices(State(state): State<Shared>) -> Result<Json<Value>, ApiError> {
    let devices = solo(&state)?
        .store
        .solo_devices()
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e))?;
    Ok(Json(json!(devices)))
}

/// `DELETE /api/devices/{id}`: ends that device credential and its open event streams.
async fn end_device(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    let ended = solo(&state)?
        .store
        .end_solo_device(&id)
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e))?;
    if !ended {
        return Err(ApiError::not_found("Unknown device"));
    }
    let _ = state.revoked.send(());
    Ok(Json(json!({ "ok": true })))
}

// --- Lock page ------------------------------------------------------------------------------

/// The lock screen (DESIGN.md `lock-card`), served by the binary: the SPA and its data stay
/// behind the lock. English by default, French when the browser prefers it.
const PAGE: &str = include_str!("lock.html");
/// The `--fm-*` tokens (DESIGN.md § Implementation path names this file the reference).
pub(crate) const TOKENS: &str = include_str!("../../../prototypes/ui-redesign/tokens.css");

/// The page's words. `{n}`, `{s}`: a number filled in by the page's script.
struct Strings {
    lang: &'static str,
    unlock_title: &'static str,
    /// The location line of a PIN lock (a PIN only binds to loopback).
    pin_where: &'static str,
    /// `{n}` = the PIN's digit count.
    pin_legend: &'static str,
    /// `{n}` = 1 to `{total}`, the PIN's digit count.
    pin_digit: &'static str,
    pin_caption: &'static str,
    master_password: &'static str,
    password_caption: &'static str,
    show: &'static str,
    hide: &'static str,
    unlock: &'static str,
    wrong_pin: &'static str,
    wrong_password: &'static str,
    left_one: &'static str,
    left_many: &'static str,
    locked: &'static str,
    offline: &'static str,
    signin_title: &'static str,
    signin_caption: &'static str,
    invite_title: &'static str,
    invite_caption: &'static str,
    email_label: &'static str,
    password_label: &'static str,
    name_label: &'static str,
    sign_in: &'static str,
    join: &'static str,
    wrong_login: &'static str,
    disabled: &'static str,
    gone: &'static str,
    /// Any refused invitation form (a bad field or a taken email: never told apart).
    invalid: &'static str,
    new_password_title: &'static str,
    new_password_caption: &'static str,
    save_password: &'static str,
    link_gone: &'static str,
    short_password: &'static str,
    refused_title: &'static str,
    refused_caption: &'static str,
}

const EN: Strings = Strings {
    lang: "en",
    unlock_title: "Unlock FluffMind",
    pin_where: "Your notes · on this computer",
    pin_legend: "{n}-digit PIN",
    pin_digit: "PIN digit {n} of {total}",
    pin_caption: "Forgot your PIN? Run fluffmind set-pin.",
    master_password: "Master password",
    password_caption: "Forgot it? Run fluffmind set-password.",
    show: "Show",
    hide: "Hide",
    unlock: "Unlock",
    wrong_pin: "Wrong PIN.",
    wrong_password: "Wrong password.",
    left_one: "1 attempt left.",
    left_many: "{n} attempts left.",
    locked: "Too many attempts. Try again in {s} s.",
    offline: "Cannot reach the server.",
    signin_title: "Sign in to FluffMind",
    signin_caption: "No account? Ask an admin for an invitation link.",
    invite_title: "Join FluffMind",
    invite_caption: "Choose your name, email and password.",
    email_label: "Email",
    password_label: "Password",
    name_label: "Name",
    sign_in: "Sign in",
    join: "Create my account",
    wrong_login: "Wrong email or password.",
    disabled: "This account is disabled.",
    gone: "This invitation link has expired or was already used.",
    invalid: "This account cannot be created: check the fields (a password has 8+ characters) or use another email.",
    new_password_title: "Set your password",
    new_password_caption: "Choose the password of your FluffMind account.",
    save_password: "Save and sign in",
    link_gone: "This link has expired or was already used.",
    short_password: "A password has 8+ characters.",
    refused_title: "You cannot sign in here",
    refused_caption: "Your sign-in service knows you, but this FluffMind has no active account for you. Ask an admin for an invitation link.",
};

const FR: Strings = Strings {
    lang: "fr",
    unlock_title: "Déverrouiller FluffMind",
    pin_where: "Vos notes · sur cet ordinateur",
    pin_legend: "Code PIN à {n} chiffres",
    pin_digit: "Chiffre {n} sur {total} du code PIN",
    pin_caption: "PIN oublié ? Lancez fluffmind set-pin.",
    master_password: "Mot de passe principal",
    password_caption: "Oublié ? Lancez fluffmind set-password.",
    show: "Afficher",
    hide: "Masquer",
    unlock: "Déverrouiller",
    wrong_pin: "Code PIN incorrect.",
    wrong_password: "Mot de passe incorrect.",
    left_one: "Encore 1 essai.",
    left_many: "Encore {n} essais.",
    locked: "Trop de tentatives. Réessayez dans {s} s.",
    offline: "Serveur injoignable.",
    signin_title: "Connexion à FluffMind",
    signin_caption: "Pas de compte ? Demandez un lien d’invitation à un admin.",
    invite_title: "Rejoindre FluffMind",
    invite_caption: "Choisissez votre nom, votre e-mail et votre mot de passe.",
    email_label: "E-mail",
    password_label: "Mot de passe",
    name_label: "Nom",
    sign_in: "Se connecter",
    join: "Créer mon compte",
    wrong_login: "E-mail ou mot de passe incorrect.",
    disabled: "Ce compte est désactivé.",
    gone: "Ce lien d’invitation a expiré ou a déjà servi.",
    invalid: "Ce compte ne peut pas être créé : vérifiez les champs (un mot de passe compte 8 caractères ou plus) ou utilisez un autre e-mail.",
    new_password_title: "Choisissez votre mot de passe",
    new_password_caption: "Choisissez le mot de passe de votre compte FluffMind.",
    save_password: "Enregistrer et se connecter",
    link_gone: "Ce lien a expiré ou a déjà servi.",
    short_password: "Un mot de passe compte 8 caractères ou plus.",
    refused_title: "Connexion impossible ici",
    refused_caption: "Votre service de connexion vous connaît, mais ce FluffMind n’a pas de compte actif pour vous. Demandez un lien d’invitation à un admin.",
};

/// What the binary's own page asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Prompt {
    /// One field per digit of the PIN (`Solo::pin_length`).
    Pin(usize),
    Password,
    /// Team mode: email + password.
    SignIn,
    /// Team mode, `/invite/{token}`: name + email + new password.
    Invitation,
    /// Team mode, `/password/{token}`: a new password for a migrated account (R7).
    NewPassword,
    /// Forward-auth (R5b): the proxy's identity has no active account here. No form.
    Refused,
}

/// One labelled field; only the first of a page takes the focus.
fn field(id: &str, label: &str, attributes: &str, first: bool) -> String {
    let autofocus = if first { " autofocus" } else { "" };
    format!(
        r#"<div class="field"><label for="{id}">{label}</label><input id="{id}" name="{id}" class="input" {attributes} required{autofocus} aria-describedby="lock-msg"></div>"#
    )
}

fn fields(list: &[String]) -> String {
    format!(r#"<div class="fields">{}</div>"#, list.concat())
}

/// `total` one-digit fields (`inputmode="numeric"`); the page's script joins them. No
/// `maxlength`: an autofilled PIN lands whole in one field, and the script spreads it.
fn pin_fields(t: &Strings, total: usize) -> String {
    let total = total.clamp(MIN_PIN, MAX_PIN_FIELDS);
    let digits: String = (1..=total)
        .map(|n| {
            let autofocus = if n == 1 { " autofocus" } else { "" };
            format!(
                r#"<input inputmode="numeric" pattern="[0-9]*" autocomplete="off" aria-label="{}" aria-describedby="lock-msg" data-pin{autofocus}>"#,
                t.pin_digit
                    .replace("{n}", &n.to_string())
                    .replace("{total}", &total.to_string())
            )
        })
        .collect();
    format!(
        r#"<fieldset class="pin"><legend class="sr-only">{}</legend>{digits}</fieldset>"#,
        t.pin_legend.replace("{n}", &total.to_string())
    )
}

/// The first language of `Accept-Language` we ship, `en` by default (q-values are ignored:
/// browsers list languages in preference order).
pub(crate) fn language(headers: &HeaderMap) -> &'static str {
    let accept = headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    for tag in accept.split(',') {
        let primary = tag.split([';', '-']).next().unwrap_or("").trim();
        if primary.eq_ignore_ascii_case("fr") {
            return "fr";
        }
        if primary.eq_ignore_ascii_case("en") {
            return "en";
        }
    }
    "en"
}

fn strings(headers: &HeaderMap) -> &'static Strings {
    match language(headers) {
        "fr" => &FR,
        _ => &EN,
    }
}

/// Only constant strings go into the page: nothing from the request is echoed.
pub(crate) fn lock_page(prompt: Prompt, headers: &HeaderMap, status: StatusCode) -> Response {
    let t = strings(headers);
    const EMAIL: &str = r#"type="email" autocomplete="username" maxlength="254""#;
    const NEW_PASSWORD: &str = r#"type="password" autocomplete="new-password" minlength="8""#;
    // The location line: a PIN's is constant; the others show the browser's own address
    // (`data-host`, filled by the script), so nothing from the request is echoed.
    let (title, here, body, button, caption, messages) = match prompt {
        Prompt::Pin(total) => (
            t.unlock_title,
            t.pin_where,
            pin_fields(t, total),
            t.unlock,
            t.pin_caption,
            format!(r#"data-s401="{}""#, t.wrong_pin),
        ),
        Prompt::Password => (
            t.unlock_title,
            "",
            format!(
                r#"<div class="field fields"><label for="secret">{}</label><div class="pw-row"><input id="secret" name="secret" class="input" type="password" autocomplete="current-password" required autofocus aria-describedby="lock-msg"><button type="button" class="btn btn-secondary btn-lg" data-show aria-pressed="false">{}</button></div></div>"#,
                t.master_password, t.show
            ),
            t.unlock,
            t.password_caption,
            format!(
                r#"data-s401="{}" data-show="{}" data-hide="{}""#,
                t.wrong_password, t.show, t.hide
            ),
        ),
        Prompt::SignIn => (
            t.signin_title,
            "",
            fields(&[
                field("email", t.email_label, EMAIL, true),
                field(
                    "password",
                    t.password_label,
                    r#"type="password" autocomplete="current-password""#,
                    false,
                ),
            ]),
            t.sign_in,
            t.signin_caption,
            format!(
                r#"data-s401="{}" data-s403="{}""#,
                t.wrong_login, t.disabled
            ),
        ),
        Prompt::Invitation => (
            t.invite_title,
            "",
            fields(&[
                field(
                    "name",
                    t.name_label,
                    r#"type="text" autocomplete="name" maxlength="100""#,
                    true,
                ),
                field("email", t.email_label, EMAIL, false),
                field("password", t.password_label, NEW_PASSWORD, false),
            ]),
            t.join,
            t.invite_caption,
            format!(
                r#"data-s401="{gone}" data-s410="{gone}" data-s400="{}""#,
                t.invalid,
                gone = t.gone
            ),
        ),
        Prompt::NewPassword => (
            t.new_password_title,
            "",
            fields(&[field("password", t.password_label, NEW_PASSWORD, true)]),
            t.save_password,
            t.new_password_caption,
            format!(
                r#"data-s401="{gone}" data-s410="{gone}" data-s400="{}""#,
                t.short_password,
                gone = t.link_gone
            ),
        ),
        Prompt::Refused => (
            t.refused_title,
            "",
            String::new(),
            "",
            t.refused_caption,
            String::new(),
        ),
    };
    // Wrong PIN, password or sign-in: the tries left before a lockout.
    let left = match prompt {
        Prompt::Pin(_) | Prompt::Password | Prompt::SignIn => format!(
            r#" data-left-one="{}" data-left-many="{}""#,
            t.left_one, t.left_many
        ),
        _ => String::new(),
    };
    let messages = format!(
        r#"{messages}{left} data-locked="{}" data-offline="{}""#,
        t.locked, t.offline
    );
    let button = match button {
        "" => String::new(),
        label => format!(
            r#"<button class="btn btn-primary btn-lg submit" type="submit">{label}</button>"#
        ),
    };
    // A link posts back to itself (the token is never echoed into the page).
    let action = match prompt {
        Prompt::Invitation | Prompt::NewPassword | Prompt::Refused => "",
        Prompt::Pin(_) | Prompt::Password | Prompt::SignIn => "/login",
    };
    let host = if here.is_empty() { "data-host" } else { "" };
    let html = PAGE
        .replace("{{tokens}}", TOKENS)
        .replace("{{lang}}", t.lang)
        .replace("{{title}}", title)
        .replace("{{host}}", host)
        .replace("{{where}}", here)
        .replace("{{fields}}", &body)
        .replace("{{button}}", &button)
        .replace("{{caption}}", caption)
        .replace("{{action}}", action)
        .replace("{{messages}}", &messages);
    (
        status,
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::HeaderName::from_static("x-frame-options"), "DENY"),
            // An invitation or set-password link carries its token in the path.
            (header::REFERRER_POLICY, "no-referrer"),
        ],
        Html(html),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_failures_lock_out_with_an_increasing_delay() {
        let mut limiter = Limiter::default();
        let start = Instant::now();
        let owner = &["owner"];
        for _ in 0..4 {
            limiter.failed(owner, start);
            assert_eq!(limiter.wait(owner, start), None);
        }
        assert_eq!(limiter.lockout(owner, start), None);
        limiter.failed(owner, start);
        assert_eq!(limiter.wait(owner, start), Some(FIRST_LOCKOUT));
        assert_eq!(limiter.wait(&["someone-else"], start), None);
        // Its whole length, however much of it went by.
        let second = start + Duration::from_secs(1);
        assert_eq!(limiter.lockout(owner, second), Some(FIRST_LOCKOUT));
        assert_eq!(limiter.lockout(owner, start + FIRST_LOCKOUT), None);

        // Once the lockout ends, each new failure doubles it.
        let later = start + FIRST_LOCKOUT;
        assert_eq!(limiter.wait(owner, later), None);
        limiter.failed(owner, later);
        assert_eq!(limiter.wait(owner, later), Some(FIRST_LOCKOUT * 2));
        let later = later + FIRST_LOCKOUT * 2;
        limiter.failed(owner, later);
        assert_eq!(limiter.wait(owner, later), Some(FIRST_LOCKOUT * 4));
        for _ in 0..20 {
            limiter.failed(owner, later);
        }
        assert_eq!(limiter.wait(owner, later), Some(MAX_LOCKOUT));

        limiter.succeeded(owner);
        assert_eq!(limiter.wait(owner, later), None);
    }

    #[test]
    fn many_clients_together_hit_the_global_ceiling() {
        let mut limiter = Limiter::default();
        let start = Instant::now();
        for client in 0..SOLO_GLOBAL_MAX - 1 {
            limiter.failed(&[&format!("10.0.0.{client}")], start);
        }
        assert_eq!(limiter.wait(&["fresh"], start), None);
        limiter.failed(&["10.0.1.1"], start);
        assert_eq!(limiter.wait(&["fresh"], start), Some(GLOBAL_WINDOW));
        assert_eq!(limiter.wait(&["fresh"], start + GLOBAL_WINDOW), None);
        // Old failures leave the window: a slow trickle never trips it.
        let later = start + GLOBAL_WINDOW;
        limiter.failed(&["10.0.1.2"], later);
        assert_eq!(limiter.wait(&["fresh"], later), None);
    }

    #[test]
    fn an_attempt_counts_against_each_of_its_keys() {
        // Team mode: the account and the client. A guesser rotating accounts from one
        // address is stopped by the address; one rotating addresses, by the account.
        let mut limiter = Limiter::with_ceiling(1000);
        let now = Instant::now();
        for i in 0..FREE_TRIES {
            let account = format!("acct:user{i}");
            assert_eq!(limiter.attempt(&[&account, "ip:203.0.113.7"], now), Ok(()));
        }
        assert!(limiter
            .wait(&["acct:other", "ip:203.0.113.7"], now)
            .is_some());
        assert_eq!(limiter.wait(&["acct:other", "ip:198.51.100.2"], now), None);
        for i in 0..FREE_TRIES {
            let ip = format!("ip:10.0.0.{i}");
            limiter.failed(&["acct:alice", &ip], now);
        }
        assert!(limiter.wait(&["acct:alice", "ip:10.9.9.9"], now).is_some());
        // Well under the team ceiling: nobody else is paused.
        assert_eq!(limiter.wait(&["acct:bob", "ip:10.9.9.9"], now), None);
        limiter.succeeded(&["acct:alice", "ip:10.0.0.0"]);
        assert_eq!(limiter.wait(&["acct:alice", "ip:10.9.9.9"], now), None);
    }

    #[test]
    fn an_attempt_is_counted_before_its_check() {
        let mut limiter = Limiter::default();
        let now = Instant::now();
        let owner = &["owner"];
        // Five checks may be in flight at once; the sixth is refused before any ends.
        for _ in 0..FREE_TRIES {
            assert_eq!(limiter.attempt(owner, now), Ok(()));
        }
        assert_eq!(limiter.attempt(owner, now), Err(FIRST_LOCKOUT));
        limiter.succeeded(owner);
        assert_eq!(limiter.attempt(owner, now), Ok(()));
        limiter.succeeded(owner);
        assert_eq!(
            limiter.recent.len(),
            FREE_TRIES as usize - 1,
            "successes are taken back"
        );
    }

    #[test]
    fn ipv6_clients_are_keyed_by_their_64() {
        let key = |ip: &str| client_key(ip.parse().unwrap());
        assert_eq!(key("203.0.113.7"), "203.0.113.7");
        assert_eq!(key("::ffff:203.0.113.7"), "203.0.113.7");
        assert_eq!(key("2001:db8:1:2::1"), "2001:db8:1:2::/64");
        assert_eq!(key("2001:db8:1:2:ffff::9"), key("2001:db8:1:2::1"));
        assert_ne!(key("2001:db8:1:3::1"), key("2001:db8:1:2::1"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn the_hash_and_the_sessions_are_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("data");
        let lock = Lock::new(Secret::Pin, "123456").unwrap();
        let file = crate::config::save_lock(&dir, &lock).await.unwrap();
        Store::open(&dir).unwrap();
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&file), 0o600);
        assert_eq!(mode(&dir.join(DB_FILE)), 0o600);
        assert_eq!(tighten_data_dir(&dir).unwrap(), Vec::<PathBuf>::new());

        // An older install: loosened files are tightened on start, and reported.
        let open = std::fs::Permissions::from_mode;
        std::fs::set_permissions(&dir, open(0o755)).unwrap();
        std::fs::set_permissions(&file, open(0o644)).unwrap();
        std::fs::set_permissions(dir.join(DB_FILE), open(0o640)).unwrap();
        let changed = tighten_data_dir(&dir).unwrap();
        assert_eq!(changed, vec![dir.clone(), file.clone(), dir.join(DB_FILE)]);
        assert_eq!((mode(&dir), mode(&file)), (0o700, 0o600));
        assert_eq!(mode(&dir.join(DB_FILE)), 0o600);
    }

    #[test]
    fn secrets_hash_to_argon2id_and_verify() {
        assert!(check_secret(Secret::Pin, "123456").is_ok());
        for bad in ["12345", "12345a", "١٢٣٤٥٦"] {
            assert!(check_secret(Secret::Pin, bad).is_err(), "{bad}");
        }
        assert!(check_secret(Secret::Password, "short").is_err());
        assert!(check_secret(Secret::Password, "long enough").is_ok());

        let hash = hash_secret("123456").unwrap();
        assert!(hash.starts_with("$argon2id$"), "{hash}");
        assert!(check_hash(&hash).is_ok());
        assert!(verify(&hash, "123456"));
        assert!(!verify(&hash, "123457"));
        assert!(check_hash("plain").is_err());
        assert!(check_hash(&hash.replace("argon2id", "argon2i")).is_err());
    }

    #[test]
    fn sessions_survive_a_reopen_and_can_be_revoked() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let token = store.create_session(None).unwrap();
        assert!(store.has_session(&token));
        assert!(!store.has_session("forged"));
        drop(store);

        let store = Store::open(dir.path()).unwrap();
        assert!(store.has_session(&token), "migrations run once");
        let other = store.create_session(None).unwrap();
        store.delete_session(&token);
        assert!(!store.has_session(&token) && store.has_session(&other));
        store.revoke_all().unwrap();
        assert!(!store.has_session(&other));
    }

    #[test]
    fn a_login_checked_against_a_replaced_secret_gets_no_session() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let before = store
            .conn()
            .query_row("SELECT COUNT(*) FROM session", [], |r| r.get::<_, i64>(0))
            .unwrap();
        // The secret changed between the argon2id check and the session: no session.
        assert_eq!(
            store
                .create_session_if(None, None, None, |_| false)
                .unwrap(),
            None
        );
        let after = store
            .conn()
            .query_row("SELECT COUNT(*) FROM session", [], |r| r.get::<_, i64>(0))
            .unwrap();
        assert_eq!(before, after);
        let token = store
            .create_session_if(None, None, None, |_| true)
            .unwrap()
            .unwrap();
        assert!(store.has_session(&token));
    }

    #[test]
    fn a_solo_device_credential_is_never_a_cookie_and_expires_when_idle() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        let day = 24 * 3600;
        let start = unix_now();
        let token = store
            .create_session_at(start, None, None, Some("Laptop"), |_| true)
            .unwrap()
            .unwrap();
        assert!(!store.has_session(&token), "not as a cookie");
        assert!(store.solo_session_at(&token, Kind::Device, start).is_some());
        let browser = store.create_session(None).unwrap();
        assert!(store.solo_session(&browser, Kind::Device).is_none());
        // Idle past 90 days ends it; each use moves the idle expiry, never past 1 year.
        assert!(store
            .solo_session_at(&token, Kind::Device, start + 91 * day)
            .is_none());
        let used = store
            .create_session_at(start, None, None, Some("Phone"), |_| true)
            .unwrap()
            .unwrap();
        for n in (60..=360).step_by(60) {
            let at = start + n * day;
            assert!(
                store.solo_session_at(&used, Kind::Device, at).is_some(),
                "day {n}"
            );
        }
        let at = start + 366 * day;
        assert!(store.solo_session_at(&used, Kind::Device, at).is_none());
        let devices = store.solo_devices().unwrap();
        assert_eq!(devices.len(), 2, "{devices:?}");
        assert_eq!(devices[0]["label"], "Phone");
        let id = devices[0]["id"].as_str().unwrap().to_string();
        assert!(store.end_solo_device(&id).unwrap());
        assert!(!store.end_solo_device(&id).unwrap());
    }

    #[test]
    fn the_session_cookie_is_found_among_others() {
        let mut headers = HeaderMap::new();
        headers.append(header::COOKIE, "a=1; fm_session_x=2".parse().unwrap());
        assert_eq!(session_token(&headers), None);
        headers.append(header::COOKIE, "b=3;fm_session=abc ; c=4".parse().unwrap());
        assert_eq!(session_token(&headers).as_deref(), Some("abc"));
    }

    #[test]
    fn the_lock_page_follows_the_browser_language() {
        let mut headers = HeaderMap::new();
        assert_eq!(strings(&headers).lang, "en");
        headers.insert(
            header::ACCEPT_LANGUAGE,
            "fr-FR,fr;q=0.9,en;q=0.8".parse().unwrap(),
        );
        assert_eq!(strings(&headers).lang, "fr");
        headers.insert(header::ACCEPT_LANGUAGE, "de,en-GB;q=0.5".parse().unwrap());
        assert_eq!(strings(&headers).lang, "en");
    }
}
