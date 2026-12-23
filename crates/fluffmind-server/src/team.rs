//! Team mode (PLAN-043 R5a): `[auth] mode = "users"`. Accounts, teams, per-vault grants and
//! invitation links live in `fluffmind.db` (the R4b store); vault entries stay in
//! `fluffmind.toml`, which admins edit from here (comments kept). No email is ever sent: an
//! invitation is a link the inviter copies.
//!
//! Roles (PRD-043): `read` (browse, search), `write` (+ edit notes and folders), `owner`
//! (+ the vault's grants and invitations). The highest grant wins, a user's own or one of
//! their teams'. Admins manage users, teams and vault entries, and own every vault. Vault
//! entry fields (a folder on the server) are admin-only: an owner could otherwise point a
//! vault at any folder the server can read.
//!
//! The gate (`server.rs::need`) decides who may call each route; the handlers here only
//! check what the gate cannot see (a body, an id that must exist).
//!
//! Public: `GET|POST /login` (`{ email, password }`), `GET|POST /invite/{token}`
//! (`{ name, email, password }`: creates the account, signs it in), `GET|POST
//! /password/{token}` (`{ password }`: a migrated account's first password, R7). Signed in:
//! `POST /logout`. Vault owners: `GET …/grants`, `PUT|DELETE …/grants/{users|teams}/{id}`
//! (`{ role }`), `POST …/invitations` (`{ role, expiresInHours? }`), all under
//! `/api/vaults/{vault}`. Admins, under `/api/admin`: `GET users`, `PATCH users/{id}`
//! (`{ name?, admin?, disabled? }`), `GET|POST teams`, `DELETE teams/{id}`,
//! `PUT|DELETE teams/{id}/members/{user}`, `POST invitations` (`{ team?, vault?, role? }`),
//! `GET vaults`, `PUT|DELETE vaults/{id}` (`vault_routes`, also served in the other modes:
//! the solo owner adds vaults too, UI-8).
//!
//! UI-9 (Settings): any account, `GET /api/sessions` (own sessions), `DELETE
//! /api/sessions/{id}`, `POST /api/sessions/revoke-all`, `POST /api/account/password` (`{
//! current, password }`, limited like `/login`). Admins: `GET invitations` (pending, no link:
//! tokens are stored hashed), `DELETE invitations/{id}`, `POST users/{id}/password-link`,
//! `POST users/{id}/sign-out`.

use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{Path as UrlPath, Request, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use axum::{Extension, Json, Router};
use rusqlite::{params, ErrorCode, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::agent::iso;
use crate::auth::{
    self, check_secret, client_key, hash_secret, random_token, token_key, unix_now, user_agent,
    verify, Kind, Limiter, Prompt, Secret, Store,
};
use crate::config::{self, RawEntry};
use crate::forward::client_ip;
use crate::server::{json_body, ApiError, AppState, Shared};
use crate::snapshot::GitMode;

/// Failures from all clients together per minute that pause every login. Logins are
/// limited per account and per client (IPv6 by /64); this ceiling only caps the argon2id
/// work (19 MiB per check) under a flood, high enough that one guesser cannot pause a team
/// (the R4b solo ceiling of 20 could).
pub const TEAM_GLOBAL_MAX: usize = 300;
const DEFAULT_INVITE_HOURS: i64 = 7 * 24;
const MAX_INVITE_HOURS: i64 = 30 * 24;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Read,
    Write,
    Owner,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Owner => "owner",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "read" => Some(Self::Read),
            "write" => Some(Self::Write),
            "owner" => Some(Self::Owner),
            _ => None,
        }
    }
}

/// The signed-in account of a request (inserted by the gate). `session` is the stored key of
/// its session, for the event streams to re-check it; `None` when a trusted proxy named it
/// (forward-auth, R5b: the account itself is re-checked).
#[derive(Clone, Debug)]
pub struct Member {
    pub id: i64,
    pub email: String,
    pub name: String,
    pub admin: bool,
    pub(crate) session: Option<String>,
}

/// Team mode of a running server.
pub(crate) struct Team {
    pub(crate) store: Store,
    /// Never held across the argon2id check (`Limiter::attempt` reserves the try).
    limiter: Mutex<Limiter>,
    pub(crate) secure_cookie: bool,
}

impl Team {
    pub(crate) fn new(data_dir: &Path, secure_cookie: bool) -> Result<Self, String> {
        Ok(Self {
            store: Store::open(data_dir)?,
            limiter: Mutex::new(Limiter::with_ceiling(TEAM_GLOBAL_MAX)),
            secure_cookie,
        })
    }

    fn limiter(&self) -> std::sync::MutexGuard<'_, Limiter> {
        self.limiter.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The account of the request's session cookie; a device credential sent as the cookie
    /// opens nothing.
    pub(crate) fn member(&self, headers: &HeaderMap) -> Option<Member> {
        auth::session_token(headers)
            .and_then(|token| self.store.member(&token_key(&token), Some(Kind::Browser)))
    }

    /// The account of a device credential (RS1, `Authorization: Bearer fm_device_…`).
    pub(crate) fn device(&self, token: &str) -> Option<Member> {
        self.store.member(&token_key(token), Some(Kind::Device))
    }

    /// The account a trusted proxy names (forward-auth, R5b), matched on the email; with
    /// `auto_create` an unknown email gets an account (no password, no grant). `Err` is the
    /// 403 to answer. No login limiter: the proxy did the sign-in.
    pub(crate) fn forwarded(&self, identity: &str, auto_create: bool) -> Result<Member, ApiError> {
        let forbidden = |message: &str| ApiError::new(StatusCode::FORBIDDEN, message);
        for _ in 0..2 {
            match self.store.account(identity)? {
                Some((_, true)) => return Err(forbidden("This account is disabled")),
                Some((member, false)) => return Ok(member),
                None if !auto_create => return Err(forbidden(
                    "Your proxy sign-in matches no FluffMind account: ask an admin to invite this email",
                )),
                None => {
                    let email = valid_email(identity).map_err(|_| {
                        forbidden("The proxy's identity header holds no email: no account can be created")
                    })?;
                    let name = email.split('@').next().unwrap_or("user").to_string();
                    match self.store.create_user(&email, &name, None, false) {
                        // Another request created it first: read it again.
                        Err(e) if e.0 == StatusCode::CONFLICT => continue,
                        other => other?,
                    };
                }
            }
        }
        Err(ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "The account was not found after its creation",
        ))
    }
}

/// Creates the first admin on a start with no admin yet (`FLUFFMIND_ADMIN_EMAIL` +
/// `FLUFFMIND_ADMIN_PASSWORD`); once an admin exists both are ignored. Returns the email of
/// the account it created.
pub fn bootstrap_admin(
    data_dir: &Path,
    email: Option<&str>,
    password: Option<&str>,
) -> Result<Option<String>, String> {
    let store = Store::open(data_dir)?;
    if store.has_admin().map_err(|e| e.1)? {
        return Ok(None);
    }
    let (Some(email), Some(password)) = (email, password.filter(|p| !p.is_empty())) else {
        return Err("Auth mode \"users\" has no admin yet: set FLUFFMIND_ADMIN_EMAIL and FLUFFMIND_ADMIN_PASSWORD for the first start".into());
    };
    let email = valid_email(email).map_err(|e| format!("FLUFFMIND_ADMIN_EMAIL: {}", e.1))?;
    check_secret(Secret::Password, password)
        .map_err(|e| format!("FLUFFMIND_ADMIN_PASSWORD: {e}"))?;
    let hash = hash_secret(password)?;
    let name = email.split('@').next().unwrap_or("admin").to_string();
    store
        .create_user(&email, &name, Some(&hash), true)
        .map_err(|e| e.1)?;
    Ok(Some(email))
}

// --- Validation ------------------------------------------------------------------------------

pub(crate) fn bad(message: &str) -> ApiError {
    ApiError::bad_request(message)
}

/// Trimmed; 3–254 characters with an `@`, no spaces or control characters.
pub(crate) fn valid_email(raw: &str) -> Result<String, ApiError> {
    let email = raw.trim();
    let ok = (3..=254).contains(&email.chars().count())
        && email.contains('@')
        && !email.chars().any(|c| c.is_whitespace() || c.is_control());
    if ok {
        Ok(email.to_string())
    } else {
        Err(bad("A valid email is required"))
    }
}

/// Trimmed; 1–100 characters, no control characters.
pub(crate) fn valid_name(raw: &str, what: &str) -> Result<String, ApiError> {
    let name = raw.trim();
    if (1..=100).contains(&name.chars().count()) && !name.chars().any(char::is_control) {
        Ok(name.to_string())
    } else {
        Err(bad(&format!("{what} must have 1 to 100 characters")))
    }
}

pub(crate) fn str_field<'a>(body: &'a Value, field: &str) -> Result<&'a str, ApiError> {
    body.get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| bad(&format!("Body must include string \"{field}\"")))
}

fn role_field(body: &Value) -> Result<Role, ApiError> {
    body.get("role")
        .and_then(Value::as_str)
        .and_then(Role::parse)
        .ok_or_else(|| bad("\"role\" must be \"read\", \"write\" or \"owner\""))
}

pub(crate) fn db(e: rusqlite::Error) -> ApiError {
    ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string())
}

fn is_constraint(e: &rusqlite::Error) -> bool {
    matches!(e, rusqlite::Error::SqliteFailure(f, _) if f.code == ErrorCode::ConstraintViolation)
}

/// How long a set-password link stays valid (the longest invitation).
pub(crate) const PASSWORD_LINK_SECS: i64 = MAX_INVITE_HOURS * 3600;

/// A set-password link token for the account `email` (`fluffmind password-link`): a migrated
/// account whose link was lost, or a forgotten password. Once used it replaces the password
/// and ends the account's sessions.
pub fn issue_password_link(data_dir: &Path, email: &str) -> Result<String, String> {
    if config::load_auth(data_dir)? != config::Auth::Users {
        return Err("Set-password links need auth mode \"users\" (team mode)".into());
    }
    let store = Store::open(data_dir)?;
    let Some((member, disabled)) = store.account(email.trim()).map_err(|e| e.1)? else {
        return Err(format!("No account {email}"));
    };
    if disabled {
        return Err(format!("{email} is disabled: enable it first"));
    }
    store
        .create_password_link(member.id, unix_now() + PASSWORD_LINK_SECS)
        .map_err(|e| e.1)
}

/// `Store::create_password_link` on an open connection (the migration's transaction).
pub(crate) fn insert_password_link(
    conn: &rusqlite::Connection,
    user: i64,
    expires_at: i64,
) -> Result<String, String> {
    let token = random_token()?;
    conn.execute(
        "INSERT INTO password_link (id, user_id, expires_at) VALUES (?1, ?2, ?3)",
        params![token_key(&token), user, expires_at],
    )
    .map_err(|e| e.to_string())?;
    Ok(token)
}

// --- Store -----------------------------------------------------------------------------------

/// What a grant names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    User(i64),
    Team(i64),
}

impl Store {
    pub(crate) fn has_admin(&self) -> Result<bool, ApiError> {
        self.conn()
            .query_row("SELECT 1 FROM user WHERE admin = 1 LIMIT 1", [], |_| Ok(()))
            .optional()
            .map(|row| row.is_some())
            .map_err(db)
    }

    /// 409 when the email is taken.
    pub fn create_user(
        &self,
        email: &str,
        name: &str,
        hash: Option<&str>,
        admin: bool,
    ) -> Result<i64, ApiError> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO user (email, name, hash, admin, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![email, name, hash, admin, unix_now()],
        )
        .map_err(|e| match is_constraint(&e) {
            true => ApiError::new(StatusCode::CONFLICT, "An account already uses this email"),
            false => db(e),
        })?;
        Ok(conn.last_insert_rowid())
    }

    /// The active account of a live session (of `kind`, any kind when `None`). A database
    /// error counts as none (fail closed). Marks the session used (`auth::seen`): a request
    /// made with it.
    pub(crate) fn member(&self, session: &str, kind: Option<Kind>) -> Option<Member> {
        self.member_at(session, kind, unix_now(), true)
    }

    /// `member` at `now`; `touch: false` only looks (an event stream re-checking its session
    /// must not keep an idle device credential alive).
    fn member_at(
        &self,
        session: &str,
        kind: Option<Kind>,
        now: i64,
        touch: bool,
    ) -> Option<Member> {
        let conn = self.conn();
        let (member, seen) = conn
            .query_row(
                "SELECT u.id, u.email, u.name, u.admin, s.last_seen_at FROM session s \
                 JOIN user u ON u.id = s.user_id \
                 WHERE s.id = ?1 AND s.expires_at > ?2 AND u.disabled = 0 \
                 AND (?3 IS NULL OR s.kind = ?3)",
                params![session, now, kind.map(Kind::name)],
                |row| {
                    let member = Member {
                        id: row.get(0)?,
                        email: row.get(1)?,
                        name: row.get(2)?,
                        admin: row.get(3)?,
                        session: Some(session.to_string()),
                    };
                    Ok((member, row.get::<_, Option<i64>>(4)?))
                },
            )
            .optional()
            .ok()
            .flatten()?;
        if touch {
            auth::seen(&conn, session, seen, now);
        }
        Some(member)
    }

    /// `user`'s live sessions, newest first: `{ id, current, kind, label, userAgent,
    /// createdAt, lastSeenAt }`, `id` the session's public id (never its stored key); `kind`
    /// `device` with its `label` for a device credential (RS1).
    fn sessions(&self, user: i64, current: Option<&str>) -> Result<Vec<Value>, ApiError> {
        let conn = self.conn();
        let mut statement = conn
            .prepare(
                "SELECT public_id, id, user_agent, created_at, last_seen_at, kind, label FROM session \
                 WHERE user_id = ?1 AND expires_at > ?2 ORDER BY created_at DESC, rowid DESC",
            )
            .map_err(db)?;
        let rows = statement
            .query_map(params![user, unix_now()], |row| {
                let created: i64 = row.get(3)?;
                Ok(json!({
                    "id": row.get::<_, Option<String>>(0)?,
                    "current": current == Some(row.get::<_, String>(1)?.as_str()),
                    "kind": row.get::<_, String>(5)?,
                    "label": row.get::<_, Option<String>>(6)?,
                    "userAgent": row.get::<_, Option<String>>(2)?,
                    "createdAt": iso(created),
                    "lastSeenAt": iso(row.get::<_, Option<i64>>(4)?.unwrap_or(created)),
                }))
            })
            .map_err(db)?;
        rows.collect::<Result<_, _>>().map_err(db)
    }

    /// Ends `user`'s session named by its public id; `false` when they have none by it.
    fn end_session(&self, user: i64, public_id: &str) -> Result<bool, ApiError> {
        self.conn()
            .execute(
                "DELETE FROM session WHERE public_id = ?1 AND user_id = ?2",
                params![public_id, user],
            )
            .map(|n| n > 0)
            .map_err(db)
    }

    /// Ends every session of `user` but the one stored as `keep`.
    fn end_sessions(&self, user: i64, keep: Option<&str>) -> Result<(), ApiError> {
        self.conn()
            .execute(
                "DELETE FROM session WHERE user_id = ?1 AND id IS NOT ?2",
                params![user, keep],
            )
            .map(|_| ())
            .map_err(db)
    }

    fn set_hash(&self, user: i64, hash: &str) -> Result<(), ApiError> {
        self.conn()
            .execute(
                "UPDATE user SET hash = ?2 WHERE id = ?1",
                params![user, hash],
            )
            .map(|_| ())
            .map_err(db)
    }

    /// `Some(disabled)` of the account `id`, `None` when there is none.
    fn user_disabled(&self, id: i64) -> Result<Option<bool>, ApiError> {
        self.conn()
            .query_row("SELECT disabled FROM user WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()
            .map_err(db)
    }

    /// Pending invitations (unused, not expired), newest first. `id` is the row number: the
    /// token itself is never stored, so no link can be shown again.
    fn invitations(&self) -> Result<Vec<Value>, ApiError> {
        let conn = self.conn();
        let mut statement = conn
            .prepare(
                "SELECT i.rowid, i.team_id, t.name, i.vault, i.role, i.created_at, i.expires_at \
                 FROM invitation i LEFT JOIN team t ON t.id = i.team_id \
                 WHERE i.used_at IS NULL AND i.expires_at > ?1 \
                 ORDER BY i.created_at DESC, i.rowid DESC",
            )
            .map_err(db)?;
        let rows = statement
            .query_map([unix_now()], |row| {
                let team = match (
                    row.get::<_, Option<i64>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ) {
                    (Some(id), Some(name)) => json!({ "id": id, "name": name }),
                    _ => Value::Null,
                };
                Ok(json!({
                    "id": row.get::<_, i64>(0)?,
                    "team": team,
                    "vault": row.get::<_, Option<String>>(3)?,
                    "role": row.get::<_, Option<String>>(4)?,
                    "createdAt": iso(row.get(5)?),
                    "expiresAt": iso(row.get(6)?),
                }))
            })
            .map_err(db)?;
        rows.collect::<Result<_, _>>().map_err(db)
    }

    /// Deletes a pending invitation; `false` when none has that id.
    fn revoke_invitation(&self, id: i64) -> Result<bool, ApiError> {
        self.conn()
            .execute(
                "DELETE FROM invitation WHERE rowid = ?1 AND used_at IS NULL",
                [id],
            )
            .map(|n| n > 0)
            .map_err(db)
    }

    /// `(account, disabled)` of `email` (case-insensitive), as forward-auth names it.
    pub(crate) fn account(&self, email: &str) -> Result<Option<(Member, bool)>, ApiError> {
        self.conn()
            .query_row(
                "SELECT id, email, name, admin, disabled FROM user WHERE email = ?1",
                [email],
                |row| {
                    let member = Member {
                        id: row.get(0)?,
                        email: row.get(1)?,
                        name: row.get(2)?,
                        admin: row.get(3)?,
                        session: None,
                    };
                    Ok((member, row.get(4)?))
                },
            )
            .optional()
            .map_err(db)
    }

    /// `member` as it is now: its session still live, or (forward-auth) its account still
    /// active. A database error counts as gone (fail closed). Never marks the session used.
    pub(crate) fn current(&self, member: &Member) -> Option<Member> {
        match &member.session {
            Some(session) => self.member_at(session, None, unix_now(), false),
            None => match self.account(&member.email) {
                Ok(Some((now, false))) if now.id == member.id => Some(now),
                _ => None,
            },
        }
    }

    /// The highest role of `member` on `vault`: their own grant or one of their teams'.
    /// Admins own every vault. A database error counts as none.
    pub(crate) fn role(&self, member: &Member, vault: &str) -> Option<Role> {
        if member.admin {
            return Some(Role::Owner);
        }
        let conn = self.conn();
        let mut statement = conn
            .prepare(
                "SELECT role FROM \"grant\" WHERE vault = ?1 AND (user_id = ?2 OR team_id IN \
                 (SELECT team_id FROM team_member WHERE user_id = ?2))",
            )
            .ok()?;
        let roles = statement
            .query_map(params![vault, member.id], |row| row.get::<_, String>(0))
            .ok()?;
        roles.filter_map(|r| Role::parse(&r.ok()?)).max()
    }

    pub fn set_grant(&self, vault: &str, subject: Subject, role: Role) -> Result<(), ApiError> {
        let (user, team) = match subject {
            Subject::User(id) => (Some(id), None),
            Subject::Team(id) => (None, Some(id)),
        };
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(db)?;
        tx.execute(
            "DELETE FROM \"grant\" WHERE vault = ?1 AND (user_id = ?2 OR team_id = ?3)",
            params![vault, user, team],
        )
        .map_err(db)?;
        tx.execute(
            "INSERT INTO \"grant\" (vault, user_id, team_id, role) VALUES (?1, ?2, ?3, ?4)",
            params![vault, user, team, role.name()],
        )
        .map_err(|e| match is_constraint(&e) {
            true => ApiError::not_found("Unknown user or team"),
            false => db(e),
        })?;
        tx.commit().map_err(db)
    }

    fn remove_grant(&self, vault: &str, subject: Subject) -> Result<bool, ApiError> {
        let (column, id) = match subject {
            Subject::User(id) => ("user_id", id),
            Subject::Team(id) => ("team_id", id),
        };
        self.conn()
            .execute(
                &format!("DELETE FROM \"grant\" WHERE vault = ?1 AND {column} = ?2"),
                params![vault, id],
            )
            .map(|n| n > 0)
            .map_err(db)
    }

    /// A vault entry is gone: its grants, pending invitations, agent tokens, public page links
    /// (their view ids with them) and everyone's preferences go too, so a new vault with the
    /// same id starts with no access and no pins.
    fn forget_vault(&self, vault: &str) -> Result<(), ApiError> {
        let conn = self.conn();
        for table in [
            "\"grant\"",
            "pref",
            "agent_token",
            "agent_vault",
            "page_link",
        ] {
            conn.execute(&format!("DELETE FROM {table} WHERE vault = ?1"), [vault])
                .map_err(db)?;
        }
        conn.execute(
            "DELETE FROM invitation WHERE vault = ?1 AND used_at IS NULL",
            [vault],
        )
        .map_err(db)?;
        Ok(())
    }

    /// A single-use link (the token; only its SHA-256 is stored) that expires at
    /// `expires_at` (unix seconds).
    pub fn create_invitation(
        &self,
        team: Option<i64>,
        vault: Option<(&str, Role)>,
        created_by: Option<i64>,
        expires_at: i64,
    ) -> Result<String, ApiError> {
        let token =
            random_token().map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e))?;
        self.conn()
            .execute(
                "INSERT INTO invitation (id, team_id, vault, role, created_by, created_at, expires_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    token_key(&token),
                    team,
                    vault.map(|v| v.0),
                    vault.map(|v| v.1.name()),
                    created_by,
                    unix_now(),
                    expires_at
                ],
            )
            .map_err(|e| match is_constraint(&e) {
                true => ApiError::not_found("Unknown team"),
                false => db(e),
            })?;
        Ok(token)
    }

    fn invitation_open(&self, token: &str, now: i64) -> Result<bool, ApiError> {
        self.conn()
            .query_row(
                "SELECT 1 FROM invitation WHERE id = ?1 AND used_at IS NULL AND expires_at > ?2",
                params![token_key(token), now],
                |_| Ok(()),
            )
            .optional()
            .map(|row| row.is_some())
            .map_err(db)
    }

    /// Uses the invitation once: creates the account and gives it the team and/or vault
    /// grant the link names, all or nothing. 410 when it is used or expired, 409 when the
    /// email is taken (the link stays usable).
    fn redeem(
        &self,
        token: &str,
        now: i64,
        email: &str,
        name: &str,
        hash: &str,
    ) -> Result<i64, ApiError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(db)?;
        let invitation = tx
            .query_row(
                "SELECT team_id, vault, role FROM invitation \
                 WHERE id = ?1 AND used_at IS NULL AND expires_at > ?2",
                params![token_key(token), now],
                |row| {
                    Ok((
                        row.get::<_, Option<i64>>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, Option<String>>(2)?,
                    ))
                },
            )
            .optional()
            .map_err(db)?;
        let Some((team, vault, role)) = invitation else {
            return Err(gone());
        };
        tx.execute(
            "INSERT INTO user (email, name, hash, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![email, name, hash, now],
        )
        // A taken email answers like bad input: an invitation link does not tell who has an
        // account.
        .map_err(|e| match is_constraint(&e) {
            true => cannot_create(),
            false => db(e),
        })?;
        let user = tx.last_insert_rowid();
        tx.execute(
            "UPDATE invitation SET used_at = ?2, used_by = ?3 WHERE id = ?1",
            params![token_key(token), now, user],
        )
        .map_err(db)?;
        if let Some(team) = team {
            tx.execute(
                "INSERT OR IGNORE INTO team_member (team_id, user_id) VALUES (?1, ?2)",
                params![team, user],
            )
            .map_err(db)?;
        }
        if let (Some(vault), Some(role)) = (vault, role) {
            tx.execute(
                "INSERT INTO \"grant\" (vault, user_id, role) VALUES (?1, ?2, ?3)",
                params![vault, user, role],
            )
            .map_err(db)?;
        }
        tx.commit().map_err(db)?;
        Ok(user)
    }

    /// A single-use link that sets the password of account `user` (a migrated account has
    /// none, R7); only its SHA-256 is stored.
    pub fn create_password_link(&self, user: i64, expires_at: i64) -> Result<String, ApiError> {
        insert_password_link(&self.conn(), user, expires_at)
            .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e))
    }

    fn password_link_open(&self, token: &str, now: i64) -> Result<bool, ApiError> {
        self.conn()
            .query_row(
                "SELECT 1 FROM password_link l JOIN user u ON u.id = l.user_id \
                 WHERE l.id = ?1 AND l.used_at IS NULL AND l.expires_at > ?2 AND u.disabled = 0",
                params![token_key(token), now],
                |_| Ok(()),
            )
            .optional()
            .map(|row| row.is_some())
            .map_err(db)
    }

    /// Uses the link once: sets the account's password and ends its other sessions. 410 when
    /// it is used, expired, or its account is disabled.
    fn use_password_link(&self, token: &str, now: i64, hash: &str) -> Result<i64, ApiError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(db)?;
        let user: Option<i64> = tx
            .query_row(
                "SELECT l.user_id FROM password_link l JOIN user u ON u.id = l.user_id \
                 WHERE l.id = ?1 AND l.used_at IS NULL AND l.expires_at > ?2 AND u.disabled = 0",
                params![token_key(token), now],
                |row| row.get(0),
            )
            .optional()
            .map_err(db)?;
        let Some(user) = user else {
            return Err(link_gone());
        };
        tx.execute(
            "UPDATE user SET hash = ?2 WHERE id = ?1",
            params![user, hash],
        )
        .map_err(db)?;
        tx.execute(
            "UPDATE password_link SET used_at = ?2 WHERE id = ?1",
            params![token_key(token), now],
        )
        .map_err(db)?;
        tx.execute("DELETE FROM session WHERE user_id = ?1", [user])
            .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok(user)
    }

    /// `(id, hash, disabled)` of the account `email` (case-insensitive).
    fn login(&self, email: &str) -> Result<Option<(i64, Option<String>, bool)>, ApiError> {
        self.conn()
            .query_row(
                "SELECT id, hash, disabled FROM user WHERE email = ?1",
                [email],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(db)
    }

    /// Changes an account. Disabling one ends its sessions; the instance always keeps one
    /// active admin (409).
    pub fn update_user(
        &self,
        id: i64,
        name: Option<&str>,
        admin: Option<bool>,
        disabled: Option<bool>,
    ) -> Result<(), ApiError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(db)?;
        let current: Option<(bool, bool)> = tx
            .query_row(
                "SELECT admin, disabled FROM user WHERE id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(db)?;
        let Some((was_admin, was_disabled)) = current else {
            return Err(ApiError::not_found("Unknown user"));
        };
        let active_admin = admin.unwrap_or(was_admin) && !disabled.unwrap_or(was_disabled);
        if was_admin && !was_disabled && !active_admin {
            let others: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM user WHERE admin = 1 AND disabled = 0 AND id != ?1",
                    [id],
                    |row| row.get(0),
                )
                .map_err(db)?;
            if others == 0 {
                return Err(ApiError::new(
                    StatusCode::CONFLICT,
                    "The instance needs at least one active admin",
                ));
            }
        }
        tx.execute(
            "UPDATE user SET name = COALESCE(?2, name), admin = COALESCE(?3, admin), \
             disabled = COALESCE(?4, disabled) WHERE id = ?1",
            params![id, name, admin, disabled],
        )
        .map_err(db)?;
        if disabled == Some(true) {
            tx.execute("DELETE FROM session WHERE user_id = ?1", [id])
                .map_err(db)?;
        }
        tx.commit().map_err(db)
    }

    fn users(&self) -> Result<Vec<Value>, ApiError> {
        let conn = self.conn();
        let mut statement = conn
            .prepare("SELECT id, email, name, admin, disabled FROM user ORDER BY email")
            .map_err(db)?;
        let rows = statement
            .query_map([], |row| {
                Ok(json!({
                    "id": row.get::<_, i64>(0)?,
                    "email": row.get::<_, String>(1)?,
                    "name": row.get::<_, String>(2)?,
                    "admin": row.get::<_, bool>(3)?,
                    "disabled": row.get::<_, bool>(4)?,
                }))
            })
            .map_err(db)?;
        rows.collect::<Result<_, _>>().map_err(db)
    }

    fn teams(&self) -> Result<Vec<Value>, ApiError> {
        let conn = self.conn();
        let mut statement = conn
            .prepare(
                "SELECT t.id, t.name, (SELECT json_group_array(user_id) FROM team_member WHERE team_id = t.id) \
                 FROM team t ORDER BY t.name",
            )
            .map_err(db)?;
        let rows = statement
            .query_map([], |row| {
                let members: String = row.get(2)?;
                Ok(json!({
                    "id": row.get::<_, i64>(0)?,
                    "name": row.get::<_, String>(1)?,
                    "members": serde_json::from_str::<Value>(&members).unwrap_or(json!([])),
                }))
            })
            .map_err(db)?;
        rows.collect::<Result<_, _>>().map_err(db)
    }

    pub fn create_team(&self, name: &str) -> Result<i64, ApiError> {
        let conn = self.conn();
        conn.execute("INSERT INTO team (name) VALUES (?1)", [name])
            .map_err(|e| match is_constraint(&e) {
                true => ApiError::new(StatusCode::CONFLICT, "A team already has this name"),
                false => db(e),
            })?;
        Ok(conn.last_insert_rowid())
    }

    /// Its memberships, grants and pending invitations go with it.
    fn delete_team(&self, id: i64) -> Result<bool, ApiError> {
        self.conn()
            .execute("DELETE FROM team WHERE id = ?1", [id])
            .map(|n| n > 0)
            .map_err(db)
    }

    pub fn add_member(&self, team: i64, user: i64) -> Result<(), ApiError> {
        self.conn()
            .execute(
                "INSERT OR IGNORE INTO team_member (team_id, user_id) VALUES (?1, ?2)",
                params![team, user],
            )
            .map(|_| ())
            .map_err(|e| match is_constraint(&e) {
                true => ApiError::not_found("Unknown team or user"),
                false => db(e),
            })
    }

    fn remove_member(&self, team: i64, user: i64) -> Result<bool, ApiError> {
        self.conn()
            .execute(
                "DELETE FROM team_member WHERE team_id = ?1 AND user_id = ?2",
                params![team, user],
            )
            .map(|n| n > 0)
            .map_err(db)
    }

    fn grants(&self, vault: &str) -> Result<Value, ApiError> {
        let conn = self.conn();
        let mut users = conn
            .prepare(
                "SELECT u.id, u.email, u.name, g.role FROM \"grant\" g JOIN user u ON u.id = g.user_id \
                 WHERE g.vault = ?1 ORDER BY u.email",
            )
            .map_err(db)?;
        let users: Vec<Value> = users
            .query_map([vault], |row| {
                Ok(json!({
                    "id": row.get::<_, i64>(0)?,
                    "email": row.get::<_, String>(1)?,
                    "name": row.get::<_, String>(2)?,
                    "role": row.get::<_, String>(3)?,
                }))
            })
            .map_err(db)?
            .collect::<Result<_, _>>()
            .map_err(db)?;
        let mut teams = conn
            .prepare(
                "SELECT t.id, t.name, g.role FROM \"grant\" g JOIN team t ON t.id = g.team_id \
                 WHERE g.vault = ?1 ORDER BY t.name",
            )
            .map_err(db)?;
        let teams: Vec<Value> = teams
            .query_map([vault], |row| {
                Ok(json!({
                    "id": row.get::<_, i64>(0)?,
                    "name": row.get::<_, String>(1)?,
                    "role": row.get::<_, String>(2)?,
                }))
            })
            .map_err(db)?
            .collect::<Result<_, _>>()
            .map_err(db)?;
        Ok(json!({ "users": users, "teams": teams }))
    }
}

// --- HTTP ------------------------------------------------------------------------------------

pub(crate) fn routes() -> Router<Shared> {
    Router::new()
        .route("/login", get(login_page).post(login))
        .route("/logout", post(logout))
        .route("/invite/{token}", get(invite_page).post(accept))
        .route("/password/{token}", get(password_page).post(set_password))
        .route("/api/vaults/{vault}/grants", get(list_grants))
        .route(
            "/api/vaults/{vault}/grants/{kind}/{id}",
            put(set_grant).delete(remove_grant),
        )
        .route("/api/vaults/{vault}/invitations", post(invite_to_vault))
        .route("/api/sessions", get(list_sessions))
        .route("/api/sessions/revoke-all", post(end_all_sessions))
        .route("/api/sessions/{id}", delete(end_session))
        .route("/api/account/password", post(change_password))
        .route("/api/admin/users", get(list_users))
        .route("/api/admin/users/{id}", patch(update_user))
        .route(
            "/api/admin/users/{id}/password-link",
            post(user_password_link),
        )
        .route("/api/admin/users/{id}/sign-out", post(sign_out_user))
        .route("/api/admin/teams", get(list_teams).post(create_team))
        .route("/api/admin/teams/{id}", delete(delete_team))
        .route(
            "/api/admin/teams/{id}/members/{user}",
            put(add_member).delete(remove_member),
        )
        .route(
            "/api/admin/invitations",
            get(list_invitations).post(admin_invite),
        )
        .route("/api/admin/invitations/{id}", delete(revoke_invitation))
}

/// Vault entries, in every mode (UI-8 onboarding): a team admin (the gate's `Need::Admin`),
/// the solo owner, or the core's bearer token; a vault's templates folder for its owners too.
pub(crate) fn vault_routes() -> Router<Shared> {
    Router::new()
        .route("/api/admin/vaults", get(list_vaults))
        .route(
            "/api/admin/vaults/{id}",
            put(put_vault).delete(delete_vault),
        )
        .route("/api/vaults/{vault}/templates", put(put_templates))
        .route(
            "/api/vaults/{vault}/history/settings",
            get(history_settings).put(put_history_settings),
        )
}

/// The days versions of a vault are kept, `0` = unlimited (ADR-036 § 8).
fn retention(state: &Shared, id: &str) -> Result<Json<Value>, ApiError> {
    let days = state
        .vault_entries()
        .into_iter()
        .find(|e| e.id == id)
        .map(|e| e.history_retention().unwrap_or(0))
        .ok_or_else(|| ApiError::not_found("Unknown vault"))?;
    Ok(Json(json!({ "days": days })))
}

async fn history_settings(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    retention(&state, &id)
}

/// `{ days }`, for the vault's owners; never relayed to a remote vault.
async fn put_history_settings(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let dir = vault_config(&state)?.ok_or_else(not_editable)?;
    let days = json_body(body)?
        .get("days")
        .and_then(Value::as_u64)
        .and_then(|days| u32::try_from(days).ok())
        .ok_or_else(|| bad("\"days\" must be a number of days (0 = unlimited)"))?;
    let _edit = state.config_edit();
    let text = config::config_text(dir).map_err(server_error)?;
    let text = config::with_history_days(&text, &id, days)
        .map_err(|e| bad(&e))?
        .ok_or_else(|| ApiError::not_found("Unknown vault"))?;
    apply(&state, dir, &text, None)?;
    retention(&state, &id)
}

fn team(state: &Shared) -> Result<&Team, ApiError> {
    state
        .team
        .as_ref()
        .ok_or_else(|| ApiError::not_found("Not found"))
}

/// The caller, `None` for the core's bearer token (a service, not an account).
type Caller = Option<Extension<Member>>;

fn gone() -> ApiError {
    ApiError::new(
        StatusCode::GONE,
        "This invitation link has expired or was already used",
    )
}

fn link_gone() -> ApiError {
    ApiError::new(
        StatusCode::GONE,
        "This link has expired or was already used",
    )
}

/// Every refused invitation form (bad field, taken email) gets this one answer.
fn cannot_create() -> ApiError {
    bad("This account cannot be created: check the fields (a password has 8+ characters) or use another email")
}

async fn login_page(State(state): State<Shared>, headers: HeaderMap) -> Result<Response, ApiError> {
    team(&state)?;
    Ok(auth::lock_page(Prompt::SignIn, &headers, StatusCode::OK))
}

/// A hash to check unknown accounts against, so an unknown email takes as long as a wrong
/// password.
fn dummy_hash() -> &'static str {
    static DUMMY: OnceLock<String> = OnceLock::new();
    DUMMY.get_or_init(|| hash_secret("not a password of anyone").unwrap_or_default())
}

async fn login(State(state): State<Shared>, request: Request) -> Result<Response, ApiError> {
    let team = team(&state)?;
    let (parts, body) = request.into_parts();
    // Behind a proxy listed in [forward_auth], the client it names (`client_ip`).
    let client = client_ip(state.forward.as_ref(), &parts.extensions, &parts.headers)
        .map_or("unknown".into(), client_key);
    let body = axum::body::to_bytes(body, auth::LOGIN_BODY_LIMIT)
        .await
        .map_err(|_| bad("Invalid body"))?;
    let body = json_body(Ok(body))?;
    let email = str_field(&body, "email")?.trim().to_string();
    let password = str_field(&body, "password")?.to_string();
    if email.is_empty() || password.is_empty() {
        return Err(bad("Email and password are required"));
    }
    let device = auth::device_name(&body)?;
    // The lookup folds ASCII case only (`COLLATE NOCASE`); the limiter key folds every case,
    // so case variants of one address share its lockout.
    let account = format!("account:{}", email.to_lowercase());
    let client = format!("client:{client}");
    let keys = [account.as_str(), client.as_str()];
    if let Err(wait) = team.limiter().attempt(&keys, Instant::now()) {
        return Ok(auth::locked_out(wait));
    }
    let found = team.store.login(&email)?;
    let hash = found
        .as_ref()
        .and_then(|(_, hash, _)| hash.clone())
        .unwrap_or_else(|| dummy_hash().to_string());
    let checked = hash.clone();
    let ok = tokio::task::spawn_blocking(move || verify(&checked, &password))
        .await
        .unwrap_or(false);
    let Some((user, _, disabled)) = found.filter(|_| ok) else {
        return Ok(auth::wrong_secret(
            &team.limiter(),
            &keys,
            "Wrong email or password",
        ));
    };
    team.limiter().succeeded(&keys);
    if disabled {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "This account is disabled",
        ));
    }
    // A password changed while this one was checked ends the sessions after writing the new
    // hash: make this one only if the hash is still the one checked.
    let token = team
        .store
        .create_session_if(
            Some(user),
            user_agent(&parts.headers).as_deref(),
            device.as_deref(),
            |conn| hash_still(conn, user, &hash),
        )
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e))?
        .ok_or_else(auth::secret_changed)?;
    if device.is_some() {
        return Ok(auth::device_signed_in(&token));
    }
    Ok(auth::signed_in(&token, team.secure_cookie))
}

/// The account's password hash is still `hash` (a read error counts as changed).
fn hash_still(conn: &rusqlite::Connection, user: i64, hash: &str) -> bool {
    conn.query_row("SELECT hash FROM user WHERE id = ?1", [user], |row| {
        row.get::<_, Option<String>>(0)
    })
    .is_ok_and(|now| now.as_deref() == Some(hash))
}

async fn logout(State(state): State<Shared>, headers: HeaderMap) -> Result<Response, ApiError> {
    let team = team(&state)?;
    let response = auth::signed_out(&team.store, &headers, team.secure_cookie);
    // No receiver (no open stream) is not an error.
    let _ = state.revoked.send(());
    Ok(response)
}

/// Tokens are 64 hex characters; anything else is no invitation.
fn is_token(token: &str) -> bool {
    token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit())
}

async fn invite_page(
    State(state): State<Shared>,
    UrlPath(token): UrlPath<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let team = team(&state)?;
    let open = is_token(&token) && team.store.invitation_open(&token, unix_now())?;
    let status = if open {
        StatusCode::OK
    } else {
        StatusCode::GONE
    };
    Ok(auth::lock_page(Prompt::Invitation, &headers, status))
}

async fn accept(
    State(state): State<Shared>,
    UrlPath(token): UrlPath<String>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let team = team(&state)?;
    // A dead link costs no argon2id work.
    if !is_token(&token) || !team.store.invitation_open(&token, unix_now())? {
        return Err(gone());
    }
    let body = json_body(body)?;
    let fields = || -> Result<_, ApiError> {
        let name = valid_name(str_field(&body, "name")?, "A name")?;
        let email = valid_email(str_field(&body, "email")?)?;
        let password = str_field(&body, "password")?.to_string();
        check_secret(Secret::Password, &password).map_err(|e| bad(&e))?;
        Ok((name, email, password))
    };
    let (name, email, password) = fields().map_err(|_| cannot_create())?;
    let hash = tokio::task::spawn_blocking(move || hash_secret(&password))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e))?;
    let user = team
        .store
        .redeem(&token, unix_now(), &email, &name, &hash)?;
    let session = team
        .store
        .create_session_from(Some(user), user_agent(&headers).as_deref())
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e))?;
    Ok(auth::signed_in(&session, team.secure_cookie))
}

async fn password_page(
    State(state): State<Shared>,
    UrlPath(token): UrlPath<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let team = team(&state)?;
    let open = is_token(&token) && team.store.password_link_open(&token, unix_now())?;
    let status = if open {
        StatusCode::OK
    } else {
        StatusCode::GONE
    };
    Ok(auth::lock_page(Prompt::NewPassword, &headers, status))
}

async fn set_password(
    State(state): State<Shared>,
    UrlPath(token): UrlPath<String>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let team = team(&state)?;
    // A dead link costs no argon2id work.
    if !is_token(&token) || !team.store.password_link_open(&token, unix_now())? {
        return Err(link_gone());
    }
    let body = json_body(body)?;
    let password = str_field(&body, "password")?.to_string();
    check_secret(Secret::Password, &password).map_err(|e| bad(&e))?;
    let hash = tokio::task::spawn_blocking(move || hash_secret(&password))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e))?;
    let user = team.store.use_password_link(&token, unix_now(), &hash)?;
    // The account's old sessions ended: their open event streams too.
    let _ = state.revoked.send(());
    let session = team
        .store
        .create_session_from(Some(user), user_agent(&headers).as_deref())
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e))?;
    Ok(auth::signed_in(&session, team.secure_cookie))
}

/// 404 for a vault that is not configured (the gate already checked the caller owns it).
fn known_vault(state: &Shared, vault: &str) -> Result<(), ApiError> {
    match state.vault_ids().iter().any(|id| id == vault) {
        true => Ok(()),
        false => Err(ApiError::not_found("Unknown vault")),
    }
}

async fn list_grants(
    State(state): State<Shared>,
    UrlPath(vault): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    let team = team(&state)?;
    known_vault(&state, &vault)?;
    Ok(Json(team.store.grants(&vault)?))
}

fn subject(kind: &str, id: i64) -> Result<Subject, ApiError> {
    match kind {
        "users" => Ok(Subject::User(id)),
        "teams" => Ok(Subject::Team(id)),
        _ => Err(ApiError::not_found("Not found")),
    }
}

async fn set_grant(
    State(state): State<Shared>,
    UrlPath((vault, kind, id)): UrlPath<(String, String, i64)>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let team = team(&state)?;
    known_vault(&state, &vault)?;
    let role = role_field(&json_body(body)?)?;
    team.store.set_grant(&vault, subject(&kind, id)?, role)?;
    Ok(Json(json!({ "ok": true })))
}

async fn remove_grant(
    State(state): State<Shared>,
    UrlPath((vault, kind, id)): UrlPath<(String, String, i64)>,
) -> Result<Json<Value>, ApiError> {
    let removed = team(&state)?
        .store
        .remove_grant(&vault, subject(&kind, id)?)?;
    Ok(Json(json!({ "removed": removed })))
}

fn expiry(body: &Value) -> Result<i64, ApiError> {
    let hours = match body.get("expiresInHours") {
        None => DEFAULT_INVITE_HOURS,
        Some(v) => v
            .as_i64()
            .filter(|h| (1..=MAX_INVITE_HOURS).contains(h))
            .ok_or_else(|| bad("\"expiresInHours\" must be 1 to 720"))?,
    };
    Ok(unix_now() + hours * 3600)
}

fn invitation(token: &str, expires_at: i64) -> Json<Value> {
    Json(json!({ "path": format!("/invite/{token}"), "expiresAt": expires_at }))
}

/// A vault owner invites someone onto their vault (a team invitation is an admin's: it
/// carries every grant of the team).
async fn invite_to_vault(
    State(state): State<Shared>,
    caller: Caller,
    UrlPath(vault): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let team = team(&state)?;
    known_vault(&state, &vault)?;
    let body = json_body(body)?;
    let role = role_field(&body)?;
    let expires_at = expiry(&body)?;
    let by = caller.map(|c| c.0.id);
    let token = team
        .store
        .create_invitation(None, Some((&vault, role)), by, expires_at)?;
    Ok(invitation(&token, expires_at))
}

async fn admin_invite(
    State(state): State<Shared>,
    caller: Caller,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let team = team(&state)?;
    let body = json_body(body)?;
    let team_id = match body.get("team") {
        None | Some(Value::Null) => None,
        Some(v) => Some(
            v.as_i64()
                .ok_or_else(|| bad("\"team\" must be a team id"))?,
        ),
    };
    let vault = match body.get("vault") {
        None | Some(Value::Null) => None,
        Some(v) => {
            let vault = v
                .as_str()
                .ok_or_else(|| bad("\"vault\" must be a vault id"))?;
            known_vault(&state, vault)?;
            Some((vault, role_field(&body)?))
        }
    };
    if team_id.is_none() && vault.is_none() {
        return Err(bad("An invitation names a team, a vault, or both"));
    }
    let expires_at = expiry(&body)?;
    let by = caller.map(|c| c.0.id);
    let token = team
        .store
        .create_invitation(team_id, vault, by, expires_at)?;
    Ok(invitation(&token, expires_at))
}

async fn list_users(State(state): State<Shared>) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(team(&state)?.store.users()?)))
}

pub(crate) fn optional_bool(body: &Value, field: &str) -> Result<Option<bool>, ApiError> {
    match body.get(field) {
        None => Ok(None),
        Some(v) => v
            .as_bool()
            .map(Some)
            .ok_or_else(|| bad(&format!("\"{field}\" must be true or false"))),
    }
}

async fn update_user(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<i64>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let team = team(&state)?;
    let body = json_body(body)?;
    let name = match body.get("name") {
        None => None,
        Some(v) => Some(valid_name(v.as_str().unwrap_or(""), "A name")?),
    };
    let admin = optional_bool(&body, "admin")?;
    let disabled = optional_bool(&body, "disabled")?;
    team.store
        .update_user(id, name.as_deref(), admin, disabled)?;
    if disabled == Some(true) {
        let _ = state.revoked.send(());
    }
    Ok(Json(json!({ "ok": true })))
}

fn ok() -> Json<Value> {
    Json(json!({ "ok": true }))
}

/// The signed-in account (a session or a trusted proxy); the core's bearer has none.
fn account(caller: Caller) -> Result<Member, ApiError> {
    caller
        .map(|c| c.0)
        .ok_or_else(|| ApiError::not_found("No account"))
}

/// `GET /api/sessions` (UI-9, Settings → Security): the caller's own sessions.
async fn list_sessions(
    State(state): State<Shared>,
    caller: Caller,
) -> Result<Json<Value>, ApiError> {
    let team = team(&state)?;
    let me = account(caller)?;
    Ok(Json(json!(team
        .store
        .sessions(me.id, me.session.as_deref())?)))
}

/// Ends one of the caller's sessions (another account's id is unknown: 404).
async fn end_session(
    State(state): State<Shared>,
    caller: Caller,
    UrlPath(id): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    let team = team(&state)?;
    let me = account(caller)?;
    if !team.store.end_session(me.id, &id)? {
        return Err(ApiError::not_found("Unknown session"));
    }
    let _ = state.revoked.send(());
    Ok(ok())
}

/// "Sign out everywhere": every session of the caller, this one included.
async fn end_all_sessions(
    State(state): State<Shared>,
    caller: Caller,
) -> Result<Response, ApiError> {
    let team = team(&state)?;
    let me = account(caller)?;
    team.store.end_sessions(me.id, None)?;
    let _ = state.revoked.send(());
    let cookie = auth::session_cookie("", 0, team.secure_cookie);
    Ok(([(axum::http::header::SET_COOKIE, cookie)], ok()).into_response())
}

/// `POST /api/account/password` `{ current, password }`: the caller's own password. The
/// current one is checked through the login limiter (same keys as `/login`); the caller's
/// other sessions end.
async fn change_password(
    State(state): State<Shared>,
    request: Request,
) -> Result<Response, ApiError> {
    let team = team(&state)?;
    let (parts, body) = request.into_parts();
    let me = parts
        .extensions
        .get::<Member>()
        .cloned()
        .ok_or_else(|| ApiError::not_found("No account"))?;
    let client = client_ip(state.forward.as_ref(), &parts.extensions, &parts.headers)
        .map_or("unknown".into(), client_key);
    let body = axum::body::to_bytes(body, auth::LOGIN_BODY_LIMIT)
        .await
        .map_err(|_| bad("Invalid body"))?;
    let body = json_body(Ok(body))?;
    let current = str_field(&body, "current")?.to_string();
    let password = str_field(&body, "password")?.to_string();
    check_secret(Secret::Password, &password).map_err(|e| bad(&e))?;

    let account = format!("account:{}", me.email.to_lowercase());
    let client = format!("client:{client}");
    let keys = [account.as_str(), client.as_str()];
    if let Err(wait) = team.limiter().attempt(&keys, Instant::now()) {
        return Ok(auth::locked_out(wait));
    }
    let hash = team
        .store
        .login(&me.email)?
        .and_then(|(_, hash, _)| hash)
        .unwrap_or_else(|| dummy_hash().to_string());
    let ok_current = tokio::task::spawn_blocking(move || verify(&hash, &current))
        .await
        .unwrap_or(false);
    if !ok_current {
        return Ok(auth::wrong_secret(&team.limiter(), &keys, "Wrong password"));
    }
    team.limiter().succeeded(&keys);
    let hash = tokio::task::spawn_blocking(move || hash_secret(&password))
        .await
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?
        .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e))?;
    team.store.set_hash(me.id, &hash)?;
    team.store.end_sessions(me.id, me.session.as_deref())?;
    let _ = state.revoked.send(());
    Ok(ok().into_response())
}

/// 404 for an unknown account, else whether it is disabled.
fn known_user(team: &Team, id: i64) -> Result<bool, ApiError> {
    team.store
        .user_disabled(id)?
        .ok_or_else(|| ApiError::not_found("Unknown user"))
}

/// `{ path, expiresAt }`: a set-password link for the account (a forgotten password), copied
/// by hand like an invitation.
async fn user_password_link(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<i64>,
) -> Result<Json<Value>, ApiError> {
    let team = team(&state)?;
    if known_user(team, id)? {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "This account is disabled: enable it first",
        ));
    }
    let expires_at = unix_now() + PASSWORD_LINK_SECS;
    let token = team.store.create_password_link(id, expires_at)?;
    Ok(Json(json!({
        "path": format!("/password/{token}"),
        "expiresAt": iso(expires_at),
    })))
}

/// Ends every session of the account.
async fn sign_out_user(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<i64>,
) -> Result<Json<Value>, ApiError> {
    let team = team(&state)?;
    known_user(team, id)?;
    team.store.end_sessions(id, None)?;
    let _ = state.revoked.send(());
    Ok(ok())
}

async fn list_invitations(State(state): State<Shared>) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(team(&state)?.store.invitations()?)))
}

async fn revoke_invitation(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<i64>,
) -> Result<Json<Value>, ApiError> {
    if !team(&state)?.store.revoke_invitation(id)? {
        return Err(ApiError::not_found("Unknown invitation"));
    }
    Ok(ok())
}

async fn list_teams(State(state): State<Shared>) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!(team(&state)?.store.teams()?)))
}

async fn create_team(
    State(state): State<Shared>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let team = team(&state)?;
    let name = valid_name(str_field(&json_body(body)?, "name")?, "A team name")?;
    let id = team.store.create_team(&name)?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id, "name": name }))).into_response())
}

async fn delete_team(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<i64>,
) -> Result<Json<Value>, ApiError> {
    let deleted = team(&state)?.store.delete_team(id)?;
    Ok(Json(json!({ "deleted": deleted })))
}

async fn add_member(
    State(state): State<Shared>,
    UrlPath((id, user)): UrlPath<(i64, i64)>,
) -> Result<Json<Value>, ApiError> {
    team(&state)?.store.add_member(id, user)?;
    Ok(Json(json!({ "ok": true })))
}

async fn remove_member(
    State(state): State<Shared>,
    UrlPath((id, user)): UrlPath<(i64, i64)>,
) -> Result<Json<Value>, ApiError> {
    let removed = team(&state)?.store.remove_member(id, user)?;
    Ok(Json(json!({ "removed": removed })))
}

pub(crate) fn entry_json(entry: &RawEntry) -> Value {
    json!({
        "id": entry.id,
        "name": entry.name,
        "path": entry.path,
        "contentRoots": entry.content_roots,
        "templates": entry.templates,
        "git": entry.git,
        "gitInit": entry.git_init,
    })
}

/// The data dir whose `fluffmind.toml` lists the vaults, or `None` when they come from
/// `--vault` (not editable). An open instance reachable off loopback answers 403: with no
/// owner to tell apart from a stranger, a vault entry would hand anyone a folder of this
/// machine.
pub(crate) fn vault_config(state: &AppState) -> Result<Option<&Path>, ApiError> {
    if state.open_off_loopback() {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "An open instance reachable from the network cannot edit vaults: lock it first",
        ));
    }
    Ok(state.data_dir().filter(|_| state.editable_vaults))
}

/// `{ editable, vaults: [{ id, name, path, contentRoots, git, gitInit }] }`, paths as
/// written in `fluffmind.toml` (`editable: false` when the server runs a `--vault` folder).
async fn list_vaults(State(state): State<Shared>) -> Result<Json<Value>, ApiError> {
    let dir = vault_config(&state)?;
    let entries = match dir {
        Some(dir) => config::raw_entries(&config::config_text(dir).map_err(server_error)?)
            .map_err(server_error)?,
        None => state
            .vault_entries()
            .into_iter()
            .map(|e| RawEntry {
                id: e.id,
                name: e.name,
                path: e.path.to_string_lossy().into_owned(),
                content_roots: e.content_roots,
                templates: e.templates,
                git: e.git,
                git_init: e.git_init,
            })
            .collect(),
    };
    let vaults: Vec<Value> = entries.iter().map(entry_json).collect();
    Ok(Json(json!({ "editable": dir.is_some(), "vaults": vaults })))
}

pub(crate) fn server_error(message: String) -> ApiError {
    ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &message)
}

pub(crate) fn not_editable() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "This server serves one --vault folder: vault entries live in fluffmind.toml",
    )
}

/// Applies a new `fluffmind.toml` text: every vault root must pass `config::check_roots`
/// (before an added one's folder is created) and open before the file is written, then the
/// server serves the new list at once.
pub(crate) fn apply(
    state: &Shared,
    dir: &Path,
    text: &str,
    created: Option<&str>,
) -> Result<(), ApiError> {
    let entries = config::parse_entries(text, dir).map_err(|e| bad(&e))?;
    config::check_roots(&entries, Some(dir)).map_err(|e| bad(&e))?;
    if let Some(entry) = created.and_then(|id| entries.iter().find(|e| e.id == id)) {
        std::fs::create_dir_all(&entry.path)
            .map_err(|e| bad(&format!("{}: {e}", entry.path.display())))?;
    }
    let vaults = state.open_vaults(entries).map_err(|e| bad(&e))?;
    config::save_config(dir, text).map_err(server_error)?;
    state.install_vaults(vaults);
    Ok(())
}

/// `templates` of a body: absent = keep, a string (empty = the default), else 400.
fn templates_field(body: &Value) -> Result<Option<String>, ApiError> {
    match body.get("templates") {
        None => Ok(None),
        Some(Value::String(folder)) => Ok(Some(folder.clone())),
        Some(_) => Err(bad("\"templates\" must be a folder (a string)")),
    }
}

/// Adds or replaces the entry `id` (`{ path, name?, contentRoots?, templates?, git?, gitInit?
/// }`; an absent `name` or `templates` keeps the current one).
async fn put_vault(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let dir = vault_config(&state)?.ok_or_else(not_editable)?;
    let body = json_body(body)?;
    let path = str_field(&body, "path")?.trim();
    if path.is_empty() {
        return Err(bad("\"path\" must not be empty"));
    }
    let name = match body.get("name") {
        None => None,
        Some(v) => Some(valid_name(
            v.as_str().ok_or_else(|| bad("\"name\" must be a string"))?,
            "A vault name",
        )?),
    };
    let content_roots = match body.get("contentRoots") {
        None => Vec::new(),
        Some(Value::Array(roots)) => roots
            .iter()
            .map(|r| r.as_str().map(str::to_string))
            .collect::<Option<_>>()
            .ok_or_else(|| bad("\"contentRoots\" must be a list of folders"))?,
        Some(_) => return Err(bad("\"contentRoots\" must be a list of folders")),
    };
    let git = match body.get("git") {
        None => GitMode::Off,
        Some(v) => v
            .as_str()
            .ok_or_else(|| bad("\"git\" must be off, commit or sync"))?
            .parse()
            .map_err(|e: String| bad(&e))?,
    };
    let raw = RawEntry {
        id: id.clone(),
        name,
        path: path.to_string(),
        content_roots,
        templates: templates_field(&body)?,
        git,
        git_init: optional_bool(&body, "gitInit")?.unwrap_or(false),
    };
    let _edit = state.config_edit();
    let text = config::config_text(dir).map_err(server_error)?;
    let created = !config::raw_entries(&text)
        .map_err(|e| bad(&e))?
        .iter()
        .any(|e| e.id == id);
    let text = config::with_vault(&text, &raw).map_err(|e| bad(&e))?;
    apply(&state, dir, &text, created.then_some(id.as_str()))?;
    // Answer the entry as kept: an absent `templates` keeps the file's value.
    let raw = config::raw_entries(&text)
        .map_err(server_error)?
        .into_iter()
        .find(|e| e.id == id)
        .unwrap_or(raw);
    let status = if created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(entry_json(&raw))).into_response())
}

/// `PUT /api/vaults/{vault}/templates` `{ templates }` (PRD-049 § 6): the vault's templates
/// folder only, for its owners (the gate's `Need::Vault(_, Owner)`: team admins, vault
/// owners, the solo owner), with the admin route's checks and write; empty = the default.
/// Answers `{ id, templates }`, the resolved folder.
async fn put_templates(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let dir = vault_config(&state)?.ok_or_else(not_editable)?;
    let body = json_body(body)?;
    let templates =
        templates_field(&body)?.ok_or_else(|| bad("\"templates\" must be a folder (a string)"))?;
    let _edit = state.config_edit();
    let text = config::config_text(dir).map_err(server_error)?;
    let text = config::with_templates(&text, &id, &templates)
        .map_err(|e| bad(&e))?
        .ok_or_else(|| ApiError::not_found("Unknown vault"))?;
    apply(&state, dir, &text, None)?;
    let folder = state
        .vault_entries()
        .into_iter()
        .find(|e| e.id == id)
        .map(|e| e.templates_folder())
        .ok_or_else(|| ApiError::not_found("Unknown vault"))?;
    Ok(Json(json!({ "id": id, "templates": folder })))
}

/// Removes the entry, its grants and pending invitations; the folder stays.
async fn delete_vault(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    let dir = vault_config(&state)?.ok_or_else(not_editable)?;
    let _edit = state.config_edit();
    let text = config::config_text(dir).map_err(server_error)?;
    let text = config::without_vault(&text, &id)
        .map_err(|e| bad(&e))?
        .ok_or_else(|| ApiError::not_found("Unknown vault"))?;
    apply(&state, dir, &text, None)?;
    if let Some(store) = state.store() {
        store.forget_vault(&id)?;
    }
    // A GitHub vault's deploy key goes with it (remove it from GitHub too).
    if let Err(e) = crate::github::delete_key(dir, &id) {
        eprintln!("vault {id}: deploy key not removed: {e}");
    }
    Ok(Json(json!({ "id": id, "deleted": true })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        (dir, store)
    }

    fn member(store: &Store, id: i64) -> Member {
        let token = store.create_session(Some(id)).unwrap();
        store.member(&token_key(&token), None).unwrap()
    }

    #[test]
    fn the_highest_grant_wins_own_or_team() {
        let (_dir, store) = store();
        let alice = store
            .create_user("alice@x.org", "Alice", None, false)
            .unwrap();
        let team = store.create_team("Writers").unwrap();
        store.add_member(team, alice).unwrap();
        let alice = member(&store, alice);
        assert_eq!(store.role(&alice, "handbook"), None);
        store
            .set_grant("handbook", Subject::User(alice.id), Role::Read)
            .unwrap();
        assert_eq!(store.role(&alice, "handbook"), Some(Role::Read));
        store
            .set_grant("handbook", Subject::Team(team), Role::Write)
            .unwrap();
        assert_eq!(store.role(&alice, "handbook"), Some(Role::Write));
        // A new grant replaces the old one for the same subject.
        store
            .set_grant("handbook", Subject::User(alice.id), Role::Owner)
            .unwrap();
        assert_eq!(store.role(&alice, "handbook"), Some(Role::Owner));
        assert_eq!(store.role(&alice, "archive"), None);
        assert!(store.remove_member(team, alice.id).unwrap());
        assert!(store
            .remove_grant("handbook", Subject::User(alice.id))
            .unwrap());
        assert_eq!(store.role(&alice, "handbook"), None);
        assert!(store
            .set_grant("handbook", Subject::Team(999), Role::Read)
            .is_err());
        let admin = store.create_user("root@x.org", "Root", None, true).unwrap();
        assert_eq!(store.role(&member(&store, admin), "any"), Some(Role::Owner));
    }

    #[test]
    fn an_invitation_is_single_use_and_expires() {
        let (_dir, store) = store();
        let team = store.create_team("Handbook").unwrap();
        let now = unix_now();
        let token = store
            .create_invitation(Some(team), Some(("handbook", Role::Write)), None, now + 60)
            .unwrap();
        assert!(store.invitation_open(&token, now).unwrap());
        let user = store
            .redeem(&token, now, "bob@x.org", "Bob", "hash")
            .unwrap();
        let bob = member(&store, user);
        assert_eq!(store.role(&bob, "handbook"), Some(Role::Write));
        let teams = store.teams().unwrap();
        assert_eq!(teams[0]["members"], json!([user]));
        assert_eq!(
            store
                .redeem(&token, now, "eve@x.org", "Eve", "hash")
                .err()
                .unwrap()
                .0,
            StatusCode::GONE
        );

        let late = store
            .create_invitation(Some(team), None, None, now + 60)
            .unwrap();
        assert!(!store.invitation_open(&late, now + 60).unwrap());
        assert_eq!(
            store
                .redeem(&late, now + 61, "eve@x.org", "Eve", "hash")
                .err()
                .unwrap()
                .0,
            StatusCode::GONE
        );
        // A taken email answers like bad input and leaves the link usable.
        let taken = store
            .create_invitation(Some(team), None, None, now + 60)
            .unwrap();
        let conflict = store.redeem(&taken, now, "BOB@x.org", "Bob 2", "hash");
        assert_eq!(conflict.err().unwrap().1, cannot_create().1);
        assert!(store.invitation_open(&taken, now).unwrap());
    }

    #[test]
    fn disabling_ends_sessions_and_one_admin_always_stays() {
        let (_dir, store) = store();
        let root = store.create_user("root@x.org", "Root", None, true).unwrap();
        let user = store.create_user("u@x.org", "U", None, false).unwrap();
        let token = store.create_session(Some(user)).unwrap();
        assert!(store.member(&token_key(&token), None).is_some());
        store.update_user(user, None, None, Some(true)).unwrap();
        assert!(store.member(&token_key(&token), None).is_none());
        let refused = store.update_user(root, None, None, Some(true));
        assert_eq!(refused.err().unwrap().0, StatusCode::CONFLICT);
        let refused = store.update_user(root, None, Some(false), None);
        assert_eq!(refused.err().unwrap().0, StatusCode::CONFLICT);
        store
            .update_user(user, None, Some(true), Some(false))
            .unwrap();
        store
            .update_user(root, Some("Old root"), Some(false), None)
            .unwrap();
        assert!(
            !store.has_session(&token),
            "a team session never opens a solo lock"
        );
    }

    #[test]
    fn a_change_waits_for_another_connections_write() {
        let (dir, store) = store();
        let user = store.create_user("u@x.org", "U", None, false).unwrap();
        // Another process (`serve` next to the CLI) is in the middle of a write, and commits only
        // once this store waits for it. A deferred transaction would fail without waiting.
        let other = rusqlite::Connection::open(dir.path().join("fluffmind.db")).unwrap();
        other
            .execute_batch("BEGIN IMMEDIATE; UPDATE user SET name = 'Una';")
            .unwrap();
        store
            .conn()
            .busy_handler(Some(move |_| other.execute_batch("COMMIT").is_ok()))
            .unwrap();
        store.update_user(user, None, None, Some(true)).unwrap();
        let users = store.users().unwrap();
        assert_eq!(users[0]["name"], "Una");
        assert_eq!(users[0]["disabled"], true);
    }

    #[test]
    fn a_login_checked_before_a_password_change_gets_no_session() {
        let (_dir, store) = store();
        let user = store
            .create_user("u@x.org", "U", Some("old-hash"), false)
            .unwrap();
        let after_check = |s: &Store| {
            s.create_session_if(Some(user), None, None, |conn| {
                hash_still(conn, user, "old-hash")
            })
            .unwrap()
        };
        assert!(after_check(&store).is_some());
        // The password changes while a login checked against the old hash is in flight.
        store.set_hash(user, "new-hash").unwrap();
        assert!(after_check(&store).is_none());
    }

    #[test]
    fn a_device_credential_opens_only_as_a_device_and_expires() {
        let (_dir, store) = store();
        let user = store.create_user("u@x.org", "U", None, false).unwrap();
        let day = 24 * 3600;
        let start = unix_now();
        let token = store
            .create_session_at(start, Some(user), None, Some("Laptop"), |_| true)
            .unwrap()
            .unwrap();
        assert!(token.starts_with(auth::DEVICE_PREFIX), "{token}");
        let key = token_key(&token);
        // Never as a cookie, never by the solo lock.
        let device = Some(Kind::Device);
        assert!(store
            .member_at(&key, Some(Kind::Browser), start, true)
            .is_none());
        assert!(!store.has_session(&token));
        assert!(store.member_at(&key, device, start, true).is_some());
        // Used daily: alive for a year after its sign-in, never longer (PRD-045 Q7).
        for n in 1..=364 {
            let at = start + n * day;
            assert!(store.member_at(&key, device, at, true).is_some(), "day {n}");
        }
        let year = start + 366 * day;
        assert!(store.member_at(&key, device, year, true).is_none());
        // Idle past 90 days (Q4).
        let idle = store
            .create_session_at(start, Some(user), None, Some("Phone"), |_| true)
            .unwrap()
            .unwrap();
        let idle = token_key(&idle);
        let at = start + 89 * day;
        assert!(store.member_at(&idle, device, at, true).is_some());
        let at = at + 91 * day;
        assert!(store.member_at(&idle, device, at, true).is_none());
    }

    #[test]
    fn an_event_stream_recheck_never_keeps_an_idle_device_alive() {
        let (_dir, store) = store();
        let user = store.create_user("u@x.org", "U", None, false).unwrap();
        let day = 24 * 3600;
        let expires = |key: &str| -> i64 {
            store
                .conn()
                .query_row("SELECT expires_at FROM session WHERE id = ?1", [key], |r| {
                    r.get(0)
                })
                .unwrap()
        };
        // Signed in 89 days ago and only streaming since: the recheck looks, never renews.
        let start = unix_now() - 89 * day;
        let token = store
            .create_session_at(start, Some(user), None, Some("Laptop"), |_| true)
            .unwrap()
            .unwrap();
        let key = token_key(&token);
        let member = store
            .member_at(&key, Some(Kind::Device), start, false)
            .unwrap();
        assert!(store.current(&member).is_some(), "still live today");
        assert_eq!(expires(&key), start + auth::DEVICE_IDLE, "not renewed");
        let later = start + 91 * day;
        assert!(store.member_at(&key, None, later, false).is_none());
        // A request made with it renews it.
        assert!(store.member(&key, Some(Kind::Device)).is_some());
        assert!(expires(&key) > start + auth::DEVICE_IDLE);
    }

    #[test]
    fn a_proxy_named_member_lives_as_long_as_its_account() {
        // Event streams re-check members with `current`: no session to look for here.
        let (_dir, store) = store();
        let id = store.create_user("ann@x.org", "Ann", None, false).unwrap();
        let (ann, disabled) = store.account("ANN@x.org").unwrap().unwrap();
        assert!(ann.session.is_none() && !disabled);
        assert_eq!(store.current(&ann).map(|m| m.id), Some(id));
        store.create_user("root@x.org", "Root", None, true).unwrap();
        store.update_user(id, None, None, Some(true)).unwrap();
        assert!(store.current(&ann).is_none(), "disabled");
        let with_session = member(
            &store,
            store.create_user("b@x.org", "B", None, false).unwrap(),
        );
        assert!(store.current(&with_session).is_some());
    }

    #[test]
    fn the_first_admin_is_created_once() {
        let dir = tempfile::tempdir().unwrap();
        let missing = bootstrap_admin(dir.path(), None, Some("long enough")).unwrap_err();
        assert!(missing.contains("FLUFFMIND_ADMIN_EMAIL"), "{missing}");
        let short = bootstrap_admin(dir.path(), Some("a@x.org"), Some("short")).unwrap_err();
        assert!(short.contains("FLUFFMIND_ADMIN_PASSWORD"), "{short}");
        assert!(bootstrap_admin(dir.path(), Some("nope"), Some("long enough")).is_err());
        assert_eq!(
            bootstrap_admin(dir.path(), Some(" a@x.org "), Some("long enough")).unwrap(),
            Some("a@x.org".into())
        );
        assert_eq!(
            bootstrap_admin(dir.path(), Some("b@x.org"), Some("other password")).unwrap(),
            None
        );
        assert_eq!(bootstrap_admin(dir.path(), None, None).unwrap(), None);
        let store = Store::open(dir.path()).unwrap();
        let (_, hash, disabled) = store.login("A@X.ORG").unwrap().unwrap();
        assert!(verify(&hash.unwrap(), "long enough") && !disabled);
    }
}
