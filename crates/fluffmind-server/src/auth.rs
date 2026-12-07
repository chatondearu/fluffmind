//! Solo lock (PLAN-043 R4b): one owner unlocks the instance with a PIN (loopback only) or a
//! master password. The argon2id hash lives in `fluffmind.toml` (`[auth]`), sessions in
//! SQLite (`fluffmind.db`, same data dir). The gate (`server.rs`) asks for a session on
//! every route except `/health` and `/login`; an HTML request gets the lock page instead of
//! the app, so nothing of the vault or the SPA renders before unlock.
//!
//! `POST /login` `{ "secret": "…" }` → 200 + session cookie, 401 wrong secret, 429 while
//! locked out (`Retry-After`). `POST /logout` ends the session.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use argon2::Argon2;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::config::CONFIG_FILE;
use crate::fsio::{create_private_dir, tighten, touch_private, PRIVATE_DIR, PRIVATE_FILE};
use crate::server::{json_body, ApiError, Shared};

pub const DB_FILE: &str = "fluffmind.db";
const COOKIE: &str = "fm_session";
const SESSION_TTL: Duration = Duration::from_secs(30 * 24 * 3600);
/// PRD-043: a PIN has 6+ digits.
const MIN_PIN: usize = 6;
const MIN_PASSWORD: usize = 8;
const LOGIN_BODY_LIMIT: usize = 64 * 1024;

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
}

impl Lock {
    /// Checks `value` (`check_secret`) and hashes it.
    pub fn new(secret: Secret, value: &str) -> Result<Self, String> {
        check_secret(secret, value)?;
        Ok(Self {
            secret,
            hash: hash_secret(value)?,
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
fn verify(hash: &str, value: &str) -> bool {
    Argon2::default()
        .verify_password(value.as_bytes(), hash)
        .is_ok()
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Sessions are stored by the SHA-256 of their token: a copy of the database opens nothing.
fn token_key(token: &str) -> String {
    format!("{:x}", Sha256::digest(token.as_bytes()))
}

// --- SQLite store ---------------------------------------------------------------------------

/// Schema steps, applied in order once each (`schema_version`); never edit a shipped step.
const MIGRATIONS: [&str; 1] = [
    "CREATE TABLE session (id TEXT PRIMARY KEY, created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL)",
];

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
        migrate(&mut conn).map_err(|e| fail(&e))?;
        Ok(Self(Mutex::new(conn)))
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        // A panic while holding the lock leaves SQLite consistent (each call is one statement).
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A new session; also drops the expired ones. Returns the token for the cookie.
    pub fn create_session(&self) -> Result<String, String> {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
        let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let now = unix_now();
        let conn = self.conn();
        conn.execute("DELETE FROM session WHERE expires_at <= ?1", [now])
            .map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO session (id, created_at, expires_at) VALUES (?1, ?2, ?3)",
            params![token_key(&token), now, now + SESSION_TTL.as_secs() as i64],
        )
        .map_err(|e| e.to_string())?;
        Ok(token)
    }

    /// A database error counts as no session (fail closed).
    pub fn has_session(&self, token: &str) -> bool {
        self.conn()
            .query_row(
                "SELECT 1 FROM session WHERE id = ?1 AND expires_at > ?2",
                params![token_key(token), unix_now()],
                |_| Ok(()),
            )
            .optional()
            .is_ok_and(|row| row.is_some())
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
/// Failures from all clients together within `GLOBAL_WINDOW` that pause every login until
/// the window clears: many addresses cannot add up to a fast guessing rate, and at most
/// this many argon2id checks (19 MiB each) run per window.
const GLOBAL_MAX: usize = 20;
const GLOBAL_WINDOW: Duration = Duration::from_secs(60);

#[derive(Default)]
struct Failures {
    count: u32,
    until: Option<Instant>,
}

/// After 5 failures in a row a key is locked out for 30 s, then each further failure
/// doubles it (up to 1 h); 20 failures from all keys in a minute pause everyone. A success
/// clears the key.
#[derive(Default)]
pub struct Limiter {
    clients: HashMap<String, Failures>,
    /// Times of the last failures from all keys (at most `GLOBAL_MAX`).
    recent: VecDeque<Instant>,
}

impl Limiter {
    /// How long `key` must still wait, if it (or everyone) is locked out.
    pub fn wait(&self, key: &str, now: Instant) -> Option<Duration> {
        let mine = self.clients.get(key).and_then(|f| f.until);
        let everyone = (self.recent.len() >= GLOBAL_MAX)
            .then(|| self.recent.front().map(|oldest| *oldest + GLOBAL_WINDOW))
            .flatten();
        let until = mine.into_iter().chain(everyone).max()?;
        (until > now).then(|| until - now)
    }

    /// Reserves one login attempt: `Err(wait)` while locked out, else it counts as a
    /// failure until `succeeded`. Counting before the argon2id check lets the check run
    /// outside the lock without parallel guesses slipping past the lockout.
    pub fn attempt(&mut self, key: &str, now: Instant) -> Result<(), Duration> {
        match self.wait(key, now) {
            Some(wait) => Err(wait),
            None => {
                self.failed(key, now);
                Ok(())
            }
        }
    }

    pub fn failed(&mut self, key: &str, now: Instant) {
        while self
            .recent
            .front()
            .is_some_and(|t| *t + GLOBAL_WINDOW <= now)
        {
            self.recent.pop_front();
        }
        if self.recent.len() >= GLOBAL_MAX {
            self.recent.pop_front();
        }
        self.recent.push_back(now);
        if self.clients.len() >= MAX_CLIENTS && !self.clients.contains_key(key) {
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
        }
    }

    /// The attempt `attempt` reserved was right: clears the key and takes that one failure
    /// back from the global count.
    pub fn succeeded(&mut self, key: &str) {
        self.clients.remove(key);
        self.recent.pop_back();
    }
}

/// The limiter key of a password login: the client address, an IPv6 client by its /64
/// (one host usually owns the whole prefix and could rotate through it).
fn client_key(ip: IpAddr) -> String {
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

/// The lock of a running server.
pub(crate) struct Solo {
    lock: Lock,
    data_dir: PathBuf,
    store: Store,
    /// Never held across the argon2id check (`Limiter::attempt` reserves the try).
    limiter: Mutex<Limiter>,
    secure_cookie: bool,
}

impl Solo {
    pub(crate) fn new(lock: Lock, data_dir: &Path, secure_cookie: bool) -> Result<Self, String> {
        Ok(Self {
            lock,
            data_dir: data_dir.to_path_buf(),
            store: Store::open(data_dir)?,
            limiter: Default::default(),
            secure_cookie,
        })
    }

    pub(crate) fn secret(&self) -> Secret {
        self.lock.secret
    }

    fn limiter(&self) -> std::sync::MutexGuard<'_, Limiter> {
        self.limiter.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The hash in `fluffmind.toml` now, so `set-pin` / `set-password` apply without a
    /// restart. `None` (no login at all, fail closed) after a switch between PIN and
    /// password (the bind rules differ: restart), or when the file no longer reads.
    fn current_hash(&self) -> Option<String> {
        match crate::config::load_lock(&self.data_dir) {
            Ok(Some(lock)) if lock.secret == self.lock.secret => Some(lock.hash),
            _ => None,
        }
    }

    pub(crate) fn has_session(&self, headers: &HeaderMap) -> bool {
        session_token(headers).is_some_and(|token| self.store.has_session(&token))
    }

    fn cookie(&self, token: &str, max_age: u64) -> HeaderValue {
        let secure = if self.secure_cookie { "; Secure" } else { "" };
        let value = format!(
            "{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={max_age}{secure}"
        );
        HeaderValue::from_str(&value).expect("token and attributes are ASCII")
    }
}

fn session_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))
        .filter(|token| !token.is_empty())
        .map(str::to_string)
}

/// Drops the session cookie from requests leaving for the legacy server: it never needs it.
pub(crate) fn strip_session_cookie(headers: &mut HeaderMap) {
    let kept: Vec<String> = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .map(|v| {
            v.split(';')
                .map(str::trim)
                .filter(|pair| {
                    pair.split_once('=')
                        .is_none_or(|(name, _)| name.trim() != COOKIE)
                })
                .collect::<Vec<_>>()
                .join("; ")
        })
        .filter(|v| !v.is_empty())
        .collect();
    headers.remove(header::COOKIE);
    for value in kept {
        if let Ok(value) = HeaderValue::from_str(&value) {
            headers.append(header::COOKIE, value);
        }
    }
}

pub(crate) fn routes() -> Router<Shared> {
    Router::new()
        .route("/login", get(page).post(login))
        .route("/logout", post(logout))
}

fn solo(state: &Shared) -> Result<&Solo, ApiError> {
    state
        .solo
        .as_ref()
        .ok_or_else(|| ApiError::not_found("Not found"))
}

async fn page(State(state): State<Shared>, headers: HeaderMap) -> Result<Response, ApiError> {
    Ok(lock_page(solo(&state)?.secret(), &headers, StatusCode::OK))
}

async fn login(State(state): State<Shared>, request: Request) -> Result<Response, ApiError> {
    let solo = solo(&state)?;
    // A PIN guards one account on one machine: every client counts against the same
    // lockout. A password is reachable from the network: per client, so a stranger cannot
    // lock the owner out (the global ceiling still caps the total rate).
    // shortcut: behind a reverse proxy every client shares the proxy's address; trusted
    // forwarded headers come with forward-auth (R5b).
    let (parts, body) = request.into_parts();
    let key = match solo.secret() {
        Secret::Pin => "owner".to_string(),
        Secret::Password => parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map_or("unknown".into(), |info| client_key(info.0.ip())),
    };
    let body = axum::body::to_bytes(body, LOGIN_BODY_LIMIT)
        .await
        .map_err(|_| ApiError::bad_request("Invalid body"))?;
    let body = json_body(Ok(body))?;
    let value = body
        .get("secret")
        .and_then(|v| v.as_str())
        .filter(|v| !v.is_empty())
        .ok_or_else(|| ApiError::bad_request("Body must include string \"secret\""))?
        .to_string();

    let reserved = solo.limiter().attempt(&key, Instant::now());
    if let Err(wait) = reserved {
        return Ok(locked_out(wait));
    }
    let Some(hash) = solo.current_hash() else {
        solo.limiter().succeeded(&key); // not a guess
        return Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "The lock changed kind or fluffmind.toml does not read: restart fluffmind",
        ));
    };
    let ok = tokio::task::spawn_blocking(move || verify(&hash, &value))
        .await
        .unwrap_or(false);
    if !ok {
        return Err(ApiError::new(StatusCode::UNAUTHORIZED, "Wrong secret"));
    }
    solo.limiter().succeeded(&key);

    let token = solo
        .store
        .create_session()
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e))?;
    Ok((
        [(
            header::SET_COOKIE,
            solo.cookie(&token, SESSION_TTL.as_secs()),
        )],
        Json(json!({ "ok": true })),
    )
        .into_response())
}

fn locked_out(wait: Duration) -> Response {
    let seconds = wait.as_secs() + 1;
    (
        StatusCode::TOO_MANY_REQUESTS,
        [(header::RETRY_AFTER, seconds.to_string())],
        Json(json!({ "error": "Too many attempts", "retryAfter": seconds })),
    )
        .into_response()
}

/// Reached only with a session (the gate).
async fn logout(State(state): State<Shared>, headers: HeaderMap) -> Result<Response, ApiError> {
    let solo = solo(&state)?;
    if let Some(token) = session_token(&headers) {
        solo.store.delete_session(&token);
    }
    Ok((
        [(header::SET_COOKIE, solo.cookie("", 0))],
        Json(json!({ "ok": true })),
    )
        .into_response())
}

// --- Lock page ------------------------------------------------------------------------------

/// The lock screen (DESIGN.md `lock-card`), served by the binary: the SPA and its data stay
/// behind the lock. English by default, French when the browser prefers it.
const PAGE: &str = include_str!("lock.html");
/// The `--fm-*` tokens (DESIGN.md § Implementation path names this file the reference).
const TOKENS: &str = include_str!("../../../prototypes/ui-redesign/tokens.css");

struct Strings {
    lang: &'static str,
    title: &'static str,
    pin_hint: &'static str,
    password_hint: &'static str,
    pin_label: &'static str,
    password_label: &'static str,
    unlock: &'static str,
    wrong_pin: &'static str,
    wrong_password: &'static str,
    /// `{s}` = seconds.
    locked: &'static str,
    offline: &'static str,
}

const EN: Strings = Strings {
    lang: "en",
    title: "FluffMind is locked",
    pin_hint: "Enter your PIN to unlock.",
    password_hint: "Enter the master password to unlock.",
    pin_label: "PIN",
    password_label: "Password",
    unlock: "Unlock",
    wrong_pin: "Wrong PIN.",
    wrong_password: "Wrong password.",
    locked: "Too many attempts. Try again in {s} s.",
    offline: "Cannot reach the server.",
};

const FR: Strings = Strings {
    lang: "fr",
    title: "FluffMind est verrouillé",
    pin_hint: "Saisissez votre code PIN pour déverrouiller.",
    password_hint: "Saisissez le mot de passe principal pour déverrouiller.",
    pin_label: "Code PIN",
    password_label: "Mot de passe",
    unlock: "Déverrouiller",
    wrong_pin: "Code PIN incorrect.",
    wrong_password: "Mot de passe incorrect.",
    locked: "Trop de tentatives. Réessayez dans {s} s.",
    offline: "Serveur injoignable.",
};

/// The first language of `Accept-Language` we ship (q-values are ignored: browsers list
/// languages in preference order).
fn strings(headers: &HeaderMap) -> &'static Strings {
    let accept = headers
        .get(header::ACCEPT_LANGUAGE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    for tag in accept.split(',') {
        let primary = tag.split([';', '-']).next().unwrap_or("").trim();
        if primary.eq_ignore_ascii_case("fr") {
            return &FR;
        }
        if primary.eq_ignore_ascii_case("en") {
            return &EN;
        }
    }
    &EN
}

/// Only constant strings go into the page: nothing from the request is echoed.
pub(crate) fn lock_page(secret: Secret, headers: &HeaderMap, status: StatusCode) -> Response {
    let t = strings(headers);
    let pin = secret == Secret::Pin;
    let html = PAGE
        .replace("{{tokens}}", TOKENS)
        .replace("{{lang}}", t.lang)
        .replace("{{title}}", t.title)
        .replace("{{hint}}", if pin { t.pin_hint } else { t.password_hint })
        .replace("{{label}}", if pin { t.pin_label } else { t.password_label })
        .replace(
            "{{input}}",
            if pin {
                r#"type="password" inputmode="numeric" pattern="[0-9]*" minlength="6" autocomplete="off""#
            } else {
                r#"type="password" autocomplete="current-password""#
            },
        )
        .replace("{{unlock}}", t.unlock)
        .replace("{{wrong}}", if pin { t.wrong_pin } else { t.wrong_password })
        .replace("{{locked}}", t.locked)
        .replace("{{offline}}", t.offline);
    (
        status,
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::HeaderName::from_static("x-frame-options"), "DENY"),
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
        for _ in 0..4 {
            limiter.failed("owner", start);
            assert_eq!(limiter.wait("owner", start), None);
        }
        limiter.failed("owner", start);
        assert_eq!(limiter.wait("owner", start), Some(FIRST_LOCKOUT));
        assert_eq!(limiter.wait("someone-else", start), None);

        // Once the lockout ends, each new failure doubles it.
        let later = start + FIRST_LOCKOUT;
        assert_eq!(limiter.wait("owner", later), None);
        limiter.failed("owner", later);
        assert_eq!(limiter.wait("owner", later), Some(FIRST_LOCKOUT * 2));
        let later = later + FIRST_LOCKOUT * 2;
        limiter.failed("owner", later);
        assert_eq!(limiter.wait("owner", later), Some(FIRST_LOCKOUT * 4));
        for _ in 0..20 {
            limiter.failed("owner", later);
        }
        assert_eq!(limiter.wait("owner", later), Some(MAX_LOCKOUT));

        limiter.succeeded("owner");
        assert_eq!(limiter.wait("owner", later), None);
    }

    #[test]
    fn many_clients_together_hit_the_global_ceiling() {
        let mut limiter = Limiter::default();
        let start = Instant::now();
        for client in 0..GLOBAL_MAX - 1 {
            limiter.failed(&format!("10.0.0.{client}"), start);
        }
        assert_eq!(limiter.wait("fresh", start), None);
        limiter.failed("10.0.1.1", start);
        assert_eq!(limiter.wait("fresh", start), Some(GLOBAL_WINDOW));
        assert_eq!(limiter.wait("fresh", start + GLOBAL_WINDOW), None);
        // Old failures leave the window: a slow trickle never trips it.
        let later = start + GLOBAL_WINDOW;
        limiter.failed("10.0.1.2", later);
        assert_eq!(limiter.wait("fresh", later), None);
    }

    #[test]
    fn an_attempt_is_counted_before_its_check() {
        let mut limiter = Limiter::default();
        let now = Instant::now();
        // Five checks may be in flight at once; the sixth is refused before any ends.
        for _ in 0..FREE_TRIES {
            assert_eq!(limiter.attempt("owner", now), Ok(()));
        }
        assert_eq!(limiter.attempt("owner", now), Err(FIRST_LOCKOUT));
        limiter.succeeded("owner");
        assert_eq!(limiter.attempt("owner", now), Ok(()));
        limiter.succeeded("owner");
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

    #[test]
    fn the_session_cookie_never_reaches_the_legacy_server() {
        let mut headers = HeaderMap::new();
        headers.append(header::COOKIE, "a=1; fm_session=tok; b=2".parse().unwrap());
        headers.append(header::COOKIE, "fm_session=tok".parse().unwrap());
        strip_session_cookie(&mut headers);
        let left: Vec<_> = headers.get_all(header::COOKIE).iter().collect();
        assert_eq!(left, ["a=1; b=2"]);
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
        let token = store.create_session().unwrap();
        assert!(store.has_session(&token));
        assert!(!store.has_session("forged"));
        drop(store);

        let store = Store::open(dir.path()).unwrap();
        assert!(store.has_session(&token), "migrations run once");
        let other = store.create_session().unwrap();
        store.delete_session(&token);
        assert!(!store.has_session(&token) && store.has_session(&other));
        store.revoke_all().unwrap();
        assert!(!store.has_session(&other));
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
