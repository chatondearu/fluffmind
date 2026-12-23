//! Agent access (PLAN-043 R6, ADR-010/011): per-vault tokens for MCP (`/api/mcp`, `mcp.rs`)
//! and the agent REST API that `fluffmind note …` (`cli.rs`) calls, with Node's paths and answers.
//!
//! A token (`fm_agent_<prefix>_<secret>`) is shown once; `fluffmind.db` keeps its SHA-256,
//! its vault and its scope (`read` or `write`). A vault accepts tokens only once its owner
//! turns agent access on. A token is never broader than the account that issued it: team
//! mode re-checks that account's role on each request (a disabled account or a lost grant
//! stops its tokens; a downgrade to `read` makes them read-only). Agent routes take only an
//! agent token, never a session (the gate, `server::need`).
//!
//! Agents (bearer token): `GET /api/agent/workspace`, `GET /api/agent/notes/search?q=&limit=`,
//! `GET /api/agent/notes/{*id}` (`…/backlinks` for its backlinks), `PUT /api/agent/notes/{*id}`
//! (`{ content, expectedContentHash? }`), `GET /api/agent/graph`, `POST /api/agent/tasks`
//! (`{ content, noteId? }`); agent API 2 (PRD-052 § 1): `POST /api/agent/notes` (create),
//! `GET /api/agent/notes?folder=&where=&keys=&limit=` (query), `PATCH …/notes/{*id}/frontmatter`,
//! `POST …/notes/{*id}/move`; agent API 3 (ADR-036 § 10): `GET /api/agent/versions?id=&before=
//! &limit=`, `POST /api/agent/versions/{version}/restore` (`{ id, expectedContentHash }`).
//! Vault owners: `GET|PATCH /api/vaults/{vault}/agent` (`{ agentEnabled }`),
//! `POST /api/vaults/{vault}/agent/tokens` (`{ name, scope }`),
//! `DELETE /api/vaults/{vault}/agent/tokens/{id}`, and app-wide Settings → Agents' list
//! `GET /api/agent/vaults` (a session, never an agent token: card A4).
//! On the machine: `fluffmind token create|list|revoke` (`issue`, `list`, `revoke`).
//!
//! Desktop (ADR-034 § 8, card A4): on a solo loopback instance outside a container
//! (`AppState::cli_link`), turning a vault on also issues `cli@<hostname>` (write) and stores it
//! in the user's `credentials.toml` for this origin; turning it off revokes it and removes the
//! entry (`CliLink`). `fluffmind agent login --desktop` does the same for one vault.
//!
//! Remote vaults (ADR-034 § 6, card A10): where this instance relays to remote servers, a token
//! may name `<server>~<vault>` (`remote::proxy` relays its calls); on the remote, a device
//! credential opens the agent routes of a vault whose agent access is on (`authenticate_device`).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{Path as UrlPath, Query, Request, State};
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Extension, Json, Router};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Map, Value};

use crate::auth::{client_key, locked_out, random_token, token_key, unix_now, Limiter, Store};
use crate::config::{load_auth, load_entries, Auth, DEFAULT_VAULT_ID};
use crate::forward::client_ip;
use crate::history;
use crate::mcp::{self, ToolError};
use crate::server::{json_body, requested_vault, required_str, ApiError, AppState, Shared};
use crate::snapshot::{Actor, Author, Via};
use crate::team::{db, Member, Role};

pub(crate) const TOKEN_PREFIX: &str = "fm_agent_";
/// The agent API's version, in `/health` `agentApi` (2: content hashes, create, frontmatter
/// patch, query and move, PRD-052 § 1; 3: note versions, ADR-036 § 10); the CLI refuses an
/// older server.
pub(crate) const AGENT_API: u64 = 3;
/// The `reason` of the 403 for a token of a vault whose agent access is off.
pub(crate) const AGENT_OFF: &str = "agent-off";
/// Active tokens per vault: far more than anyone hands out.
const MAX_TOKENS: i64 = 100;
/// Requests per token per minute (`Agents::allow`).
const RATE_PER_MINUTE: u32 = 600;
const WINDOW: Duration = Duration::from_secs(60);
/// Bounds the memory of the per-token counters.
const MAX_TRACKED: usize = 10_000;
/// Failed token checks from all clients per minute that pause every check. A token has 192
/// random bits, so this only caps a flood; each client is locked out after 5 failures.
const BAD_TOKEN_CEILING: usize = 100_000;

/// What an agent request may do, inserted by the gate (or fixed by `fluffmind mcp`).
#[derive(Clone, Debug)]
pub struct AgentAuth {
    pub vault: String,
    /// `Read` or `Write`, already capped by the issuing account's role.
    pub scope: Role,
    /// `None` over stdio (no token).
    pub token: Option<String>,
    /// Who its writes are committed as.
    pub(crate) actor: Actor,
}

/// Rate limits of the agent routes.
pub(crate) struct Agents {
    /// Failed token checks, per client.
    bad: Mutex<Limiter>,
    /// Requests per token in the current window: (window start, count).
    rates: Mutex<HashMap<String, (Instant, u32)>>,
}

impl Default for Agents {
    fn default() -> Self {
        Self {
            bad: Mutex::new(Limiter::with_ceiling(BAD_TOKEN_CEILING)),
            rates: Mutex::default(),
        }
    }
}

impl Agents {
    fn bad(&self) -> std::sync::MutexGuard<'_, Limiter> {
        self.bad.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `Err(wait)` once `token` made `RATE_PER_MINUTE` requests in its window.
    fn allow(&self, token: &str, now: Instant) -> Result<(), Duration> {
        let mut rates = self.rates.lock().unwrap_or_else(|e| e.into_inner());
        if rates.len() >= MAX_TRACKED && !rates.contains_key(token) {
            rates.retain(|_, (start, _)| now.duration_since(*start) < WINDOW);
        }
        let (start, count) = rates.entry(token.to_string()).or_insert((now, 0));
        if now.duration_since(*start) >= WINDOW {
            (*start, *count) = (now, 0);
        }
        if *count >= RATE_PER_MINUTE {
            return Err(WINDOW - now.duration_since(*start));
        }
        *count += 1;
        Ok(())
    }
}

// --- Store -----------------------------------------------------------------------------------

/// A live token, as `fluffmind.db` holds it.
struct Found {
    id: String,
    vault: String,
    scope: Role,
    created_by: Option<i64>,
    enabled: bool,
    name: String,
}

/// The public fields of a token row (never its hash).
const COLUMNS: &str = "id, name, scope, prefix, created_at, last_used_at, revoked_at, vault";

fn row_json(row: &rusqlite::Row) -> rusqlite::Result<Value> {
    let time = |i: usize| -> rusqlite::Result<Value> {
        Ok(row
            .get::<_, Option<i64>>(i)?
            .map_or(Value::Null, |t| iso(t).into()))
    };
    Ok(json!({
        "id": row.get::<_, String>(0)?,
        "name": row.get::<_, String>(1)?,
        "scope": row.get::<_, String>(2)?,
        "tokenPrefix": row.get::<_, String>(3)?,
        "createdAt": time(4)?,
        "lastUsedAt": time(5)?,
        "revokedAt": time(6)?,
        "vault": row.get::<_, String>(7)?,
    }))
}

impl Store {
    pub fn agent_enabled(&self, vault: &str) -> Result<bool, ApiError> {
        self.conn()
            .query_row(
                "SELECT 1 FROM agent_vault WHERE vault = ?1",
                [vault],
                |_| Ok(()),
            )
            .optional()
            .map(|row| row.is_some())
            .map_err(db)
    }

    pub fn set_agent_enabled(&self, vault: &str, enabled: bool) -> Result<(), ApiError> {
        let sql = match enabled {
            true => "INSERT OR IGNORE INTO agent_vault (vault) VALUES (?1)",
            false => "DELETE FROM agent_vault WHERE vault = ?1",
        };
        self.conn().execute(sql, [vault]).map(|_| ()).map_err(db)
    }

    /// A new token for `vault` (agent access on); returns its row and the plaintext, which is
    /// never stored. `by` is the issuing account (`None`: the solo owner).
    pub fn create_agent_token(
        &self,
        vault: &str,
        name: &str,
        scope: Role,
        by: Option<i64>,
    ) -> Result<(Value, String), ApiError> {
        let random =
            random_token().map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e))?;
        let (prefix, secret) = random.split_at(8);
        let token = format!("{TOKEN_PREFIX}{prefix}_{}", &secret[..48]);
        let id = random_token()
            .map_err(|e| ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e))?[..32]
            .to_string();
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(db)?;
        let enabled = tx
            .query_row(
                "SELECT 1 FROM agent_vault WHERE vault = ?1",
                [vault],
                |_| Ok(()),
            )
            .optional()
            .map_err(db)?
            .is_some();
        if !enabled {
            return Err(ApiError::bad_request(
                "Enable agent access for this vault before creating tokens",
            ));
        }
        let active: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM agent_token WHERE vault = ?1 AND revoked_at IS NULL",
                [vault],
                |row| row.get(0),
            )
            .map_err(db)?;
        if active >= MAX_TOKENS {
            return Err(ApiError::bad_request(&format!(
                "At most {MAX_TOKENS} active agent tokens per vault: revoke one first"
            )));
        }
        tx.execute(
            "INSERT INTO agent_token (id, vault, name, scope, prefix, hash, created_by, created_at) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![id, vault, name, scope.name(), prefix, token_key(&token), by, unix_now()],
        )
        .map_err(db)?;
        let row = tx
            .query_row(
                &format!("SELECT {COLUMNS} FROM agent_token WHERE id = ?1"),
                [&id],
                row_json,
            )
            .map_err(db)?;
        tx.commit().map_err(db)?;
        Ok((row, token))
    }

    /// Every token of `vault` (`None`: of every vault), revoked ones included, oldest first
    /// (tokens made in one second keep the order they were made in: `rowid`, not the random id).
    pub fn agent_tokens(&self, vault: Option<&str>) -> Result<Vec<Value>, ApiError> {
        let conn = self.conn();
        let mut statement = conn
            .prepare(&format!(
                "SELECT {COLUMNS} FROM agent_token WHERE ?1 IS NULL OR vault = ?1 ORDER BY created_at, rowid"
            ))
            .map_err(db)?;
        let rows = statement.query_map([vault], row_json).map_err(db)?;
        rows.collect::<Result<_, _>>().map_err(db)
    }

    /// `false` when there is no token `id` (of `vault`, when given); revoking twice is fine.
    pub fn revoke_agent_token(&self, vault: Option<&str>, id: &str) -> Result<bool, ApiError> {
        let conn = self.conn();
        let found = conn
            .query_row(
                "SELECT 1 FROM agent_token WHERE id = ?1 AND (?2 IS NULL OR vault = ?2)",
                params![id, vault],
                |_| Ok(()),
            )
            .optional()
            .map_err(db)?
            .is_some();
        if found {
            conn.execute(
                "UPDATE agent_token SET revoked_at = ?1 WHERE id = ?2 AND revoked_at IS NULL",
                params![unix_now(), id],
            )
            .map_err(db)?;
        }
        Ok(found)
    }

    /// Revokes the live token of `vault` whose secret is `token`; `false` when there is none.
    pub fn revoke_agent_secret(&self, vault: &str, token: &str) -> Result<bool, ApiError> {
        self.conn()
            .execute(
                "UPDATE agent_token SET revoked_at = ?1 WHERE vault = ?2 AND hash = ?3 AND revoked_at IS NULL",
                params![unix_now(), vault, token_key(token)],
            )
            .map(|n| n > 0)
            .map_err(db)
    }

    /// Revokes every live token of `vault` named `name`; answers how many.
    pub fn revoke_agent_tokens_named(&self, vault: &str, name: &str) -> Result<usize, ApiError> {
        self.conn()
            .execute(
                "UPDATE agent_token SET revoked_at = ?1 WHERE vault = ?2 AND name = ?3 AND revoked_at IS NULL",
                params![unix_now(), vault, name],
            )
            .map_err(db)
    }

    /// `token` is a token of `vault` named `name` (live or revoked).
    pub fn agent_token_named(
        &self,
        vault: &str,
        token: &str,
        name: &str,
    ) -> Result<bool, ApiError> {
        self.conn()
            .query_row(
                "SELECT 1 FROM agent_token WHERE vault = ?1 AND hash = ?2 AND name = ?3",
                params![vault, token_key(token), name],
                |_| Ok(()),
            )
            .optional()
            .map(|row| row.is_some())
            .map_err(db)
    }

    /// The live token `token` names; stamps its last use (at most once a minute).
    fn resolve_agent_token(&self, token: &str) -> Result<Option<Found>, ApiError> {
        let conn = self.conn();
        let found = conn
            .query_row(
                "SELECT t.id, t.vault, t.scope, t.created_by, a.vault IS NOT NULL, t.name FROM agent_token t \
                 LEFT JOIN agent_vault a ON a.vault = t.vault WHERE t.hash = ?1 AND t.revoked_at IS NULL",
                [token_key(token)],
                |row| {
                    Ok(Found {
                        id: row.get(0)?,
                        vault: row.get(1)?,
                        scope: Role::parse(&row.get::<_, String>(2)?).unwrap_or(Role::Read),
                        created_by: row.get(3)?,
                        enabled: row.get(4)?,
                        name: row.get(5)?,
                    })
                },
            )
            .optional()
            .map_err(db)?;
        if let Some(found) = &found {
            let now = unix_now();
            conn.execute(
                "UPDATE agent_token SET last_used_at = ?1 WHERE id = ?2 \
                 AND (last_used_at IS NULL OR last_used_at <= ?1 - 60)",
                params![now, found.id],
            )
            .map_err(db)?;
        }
        Ok(found)
    }

    /// The account `id` while it is active (team mode: the issuer of a token or a page link).
    pub(crate) fn active_member(&self, id: i64) -> Result<Option<Member>, ApiError> {
        self.conn()
            .query_row(
                "SELECT id, email, name, admin FROM user WHERE id = ?1 AND disabled = 0",
                [id],
                |row| {
                    Ok(Member {
                        id: row.get(0)?,
                        email: row.get(1)?,
                        name: row.get(2)?,
                        admin: row.get(3)?,
                        session: None,
                    })
                },
            )
            .optional()
            .map_err(db)
    }
}

// --- Gate ------------------------------------------------------------------------------------

/// `Authorization: Bearer fm_agent_…`.
fn bearer(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.trim().split_once(' ')?;
    let token = token.trim();
    (scheme.eq_ignore_ascii_case("bearer") && token.starts_with(TOKEN_PREFIX)).then_some(token)
}

/// The agent token of `request`, checked against `fluffmind.db`, its rate limits and (team
/// mode) its issuer's role now. `Err` is the answer to send.
// The refusal is the response itself (a 429 carries `Retry-After`), built once per request.
#[allow(clippy::result_large_err)]
pub(crate) fn authenticate(state: &AppState, request: &Request) -> Result<AgentAuth, Response> {
    let refused = |status, message: &str| ApiError::new(status, message).into_response();
    let store = state.store().ok_or_else(|| {
        refused(
            StatusCode::SERVICE_UNAVAILABLE,
            "Agent tokens need a data dir (fluffmind.db)",
        )
    })?;
    let Some(token) = bearer(request.headers()) else {
        return Err(refused(
            StatusCode::UNAUTHORIZED,
            "Missing agent token: send Authorization: Bearer fm_agent_…",
        ));
    };
    let client = client_ip(
        state.forward.as_ref(),
        request.extensions(),
        request.headers(),
    )
    .map_or("unknown".into(), client_key);
    let keys = [client.as_str()];
    // A token presented is a guess until it checks out (counted first, as a login).
    if let Err(wait) = state.agents.bad().attempt(&keys, Instant::now()) {
        return Err(locked_out(wait));
    }
    let found = store
        .resolve_agent_token(token)
        .map_err(IntoResponse::into_response)?;
    let Some(found) = found else {
        return Err(refused(
            StatusCode::UNAUTHORIZED,
            "Invalid or revoked agent token",
        ));
    };
    state.agents.bad().succeeded(&keys);
    if let Err(wait) = state.agents.allow(&found.id, Instant::now()) {
        return Err(locked_out(wait));
    }
    if !found.enabled {
        // `agent-off`: the CLI tells this permission state from an outage (card A6).
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "Agent access is disabled for this vault".into(),
            Some(AGENT_OFF),
        )
        .into_response());
    }
    let scope =
        match (&state.team, found.created_by) {
            (Some(_), Some(user)) => {
                let role = store
                    .active_member(user)
                    .map_err(IntoResponse::into_response)?
                    .and_then(|member| store.role(&member, &found.vault));
                match role {
                    Some(role) => found.scope.min(role),
                    None => return Err(refused(
                        StatusCode::FORBIDDEN,
                        "The account that issued this agent token can no longer read this vault",
                    )),
                }
            }
            (None, None) => found.scope,
            // A token of the other mode (the instance switched between solo and team): nobody
            // here vouches for it.
            _ => {
                return Err(refused(
                    StatusCode::UNAUTHORIZED,
                    "Invalid or revoked agent token",
                ))
            }
        };
    Ok(AgentAuth {
        vault: found.vault,
        scope,
        token: Some(found.id),
        actor: Actor {
            author: found.created_by.map_or(Author::Owner, Author::User),
            via: Some(Via::Agent(found.name)),
        },
    })
}

/// A device credential (`fm_device_…`, ADR-025 § 3) on an agent route, `?vault=<id>`: another
/// machine's app relaying its agents' calls (ADR-034 § 6, card A10). Taken only while that
/// vault's agent access is on here, as the device's account: the solo owner writes, a team
/// member gets their role on the vault, at most `write`. A device whose row is gone is a 401
/// (the app reads it as `signed-out`); anything else refused is a 403.
#[allow(clippy::result_large_err)]
pub(crate) fn authenticate_device(
    state: &AppState,
    request: &Request,
    token: &str,
) -> Result<AgentAuth, Response> {
    let forbidden = || ApiError::new(StatusCode::FORBIDDEN, "Forbidden").into_response();
    let account = match (&state.team, &state.solo) {
        (Some(team), _) => team.device(token).map(Some),
        (None, Some(solo)) => solo.session(request.headers(), Some(token)).map(|_| None),
        (None, None) => None,
    };
    let (Some(account), Some(store)) = (account, state.store()) else {
        return Err(ApiError::new(StatusCode::UNAUTHORIZED, "Unauthorized").into_response());
    };
    let vault = requested_vault(request.uri())
        .filter(|id| state.vault_ids().contains(id))
        .ok_or_else(forbidden)?;
    let role = match &account {
        Some(member) => store.role(member, &vault),
        None => Some(Role::Owner),
    };
    let scope = role.ok_or_else(forbidden)?.min(Role::Write);
    if !store
        .agent_enabled(&vault)
        .map_err(IntoResponse::into_response)?
    {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "Agent access is disabled for this vault".into(),
            Some(AGENT_OFF),
        )
        .into_response());
    }
    if let Err(wait) = state.agents.allow(&token_key(token), Instant::now()) {
        return Err(locked_out(wait));
    }
    if !matches!(*request.method(), Method::GET | Method::HEAD) {
        eprintln!(
            "agent write {} {} on vault {vault} through a device credential",
            request.method(),
            request.uri().path()
        );
    }
    Ok(AgentAuth {
        vault,
        scope,
        token: None,
        actor: Actor {
            author: account.map_or(Author::Owner, |member| Author::User(member.id)),
            via: Some(Via::Device(store.device_label(token))),
        },
    })
}

// --- HTTP ------------------------------------------------------------------------------------

pub(crate) fn routes() -> Router<Shared> {
    Router::new()
        .route("/api/agent/workspace", get(workspace))
        .route("/api/agent/graph", get(graph))
        .route("/api/agent/tasks", post(task))
        .route("/api/agent/versions", get(versions))
        .route("/api/agent/versions/{version}/restore", post(restore))
        .route("/api/agent/notes/search", get(search))
        .route("/api/agent/notes", get(query).post(create_note))
        .route(
            "/api/agent/notes/{*id}",
            get(read_note)
                .put(write_note)
                .post(move_note)
                .patch(patch_frontmatter),
        )
        .route("/api/agent/vaults", get(owned_vaults))
        .route("/api/vaults/{vault}/agent", get(status).patch(enable))
        .route("/api/vaults/{vault}/agent/tokens", post(create_token))
        .route(
            "/api/vaults/{vault}/agent/tokens/{id}",
            delete(revoke_token),
        )
}

/// REST answers are capped as MCP tool answers (`mcp::MAX_OUTPUT`): a bigger graph or note
/// is a 422 to narrow.
fn bounded(value: Value) -> Result<Json<Value>, ApiError> {
    let size = serde_json::to_vec(&value).map_or(0, |bytes| bytes.len());
    if size > mcp::MAX_OUTPUT {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            &format!(
                "The result is {size} bytes, over the {}-byte limit of an agent answer: narrow the request",
                mcp::MAX_OUTPUT
            ),
        ));
    }
    Ok(Json(value))
}

async fn workspace(
    State(state): State<Shared>,
    Extension(auth): Extension<AgentAuth>,
) -> Result<Json<Value>, ApiError> {
    bounded(mcp::get_workspace(&state, &auth)?)
}

async fn graph(
    State(state): State<Shared>,
    Extension(auth): Extension<AgentAuth>,
) -> Result<Json<Value>, ApiError> {
    bounded(mcp::get_graph(&state, &auth).await?)
}

/// `limit` defaults to 20 and is clamped to 1–100, as the MCP tool.
async fn search(
    State(state): State<Shared>,
    Extension(auth): Extension<AgentAuth>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<Value>, ApiError> {
    let query = params.get("q").map_or("", String::as_str);
    let limit = params
        .get("limit")
        .and_then(|l| l.trim().parse().ok())
        .unwrap_or(20);
    bounded(mcp::search_notes(&state, &auth, query, limit).await?)
}

/// `…/{id}/backlinks` lists the backlinks of `{id}` (as Node: a note named `backlinks` in a
/// folder is not readable here).
async fn read_note(
    State(state): State<Shared>,
    Extension(auth): Extension<AgentAuth>,
    UrlPath(id): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    match id
        .strip_suffix("/backlinks")
        .filter(|note| !note.is_empty())
    {
        Some(note) => bounded(mcp::list_backlinks(&state, &auth, note).await?),
        None => bounded(mcp::read_note(&state, &auth, &id).await?),
    }
}

/// `expectedContentHash` of a body: absent, or a string (checked by the tool).
fn expected_hash(body: &Value) -> Result<Option<&str>, ApiError> {
    match body.get("expectedContentHash") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(hash)) => Ok(Some(hash)),
        Some(_) => Err(ApiError::bad_request(
            "\"expectedContentHash\" must be a sha256 hex digest",
        )),
    }
}

/// `{ content, expectedContentHash? }` → `{ committed, pushed, contentHash }`.
async fn write_note(
    State(state): State<Shared>,
    Extension(auth): Extension<AgentAuth>,
    UrlPath(id): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ToolError> {
    mcp::require_write(&auth)?;
    let body = json_body(body)?;
    let content = body
        .get("content")
        .and_then(Value::as_str)
        .ok_or_else(|| ApiError::bad_request("Missing \"content\" in request body"))?;
    let hash = mcp::write_note(&state, &auth, &id, content, expected_hash(&body)?).await?;
    Ok(Json(
        json!({ "committed": false, "pushed": false, "contentHash": hash }),
    ))
}

/// `{ id, content?, frontmatter?, template? }` → `{ id, contentHash }` (`mcp::create_note`).
async fn create_note(
    State(state): State<Shared>,
    Extension(auth): Extension<AgentAuth>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    mcp::require_write(&auth)?;
    let body = json_body(body)?;
    let id = required_str(&body, "id")?;
    let text = |key: &str| match body.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => Err(ApiError::bad_request(&format!(
            "\"{key}\" must be a string"
        ))),
    };
    let frontmatter = match body.get("frontmatter") {
        None | Some(Value::Null) => None,
        Some(Value::Object(map)) => Some(map),
        Some(_) => {
            return Err(ApiError::bad_request(
                "\"frontmatter\" must be a plain object",
            ))
        }
    };
    let (content, template) = (text("content")?, text("template")?);
    Ok(Json(
        mcp::create_note(&state, &auth, id, content, frontmatter, template).await?,
    ))
}

/// `GET /api/agent/notes?folder=&where=key=value&keys=a,b&limit=` (`mcp::query_notes`; `limit`
/// defaults to 1 000; outside 1–1 000 it is a 400, as the MCP tool's).
async fn query(
    State(state): State<Shared>,
    Extension(auth): Extension<AgentAuth>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<Value>, ApiError> {
    let keys: Vec<String> = params
        .get("keys")
        .map(|keys| {
            keys.split(',')
                .map(str::trim)
                .filter(|k| !k.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let limit = match params.get("limit") {
        None => mcp::MAX_QUERY,
        Some(limit) => limit
            .trim()
            .parse()
            .ok()
            .filter(|l| (1..=mcp::MAX_QUERY).contains(l))
            .ok_or_else(|| ApiError::bad_request("\"limit\" must be an integer from 1 to 1000"))?,
    };
    let folder = params.get("folder").map_or("", String::as_str);
    let filter = params.get("where").map(String::as_str);
    bounded(mcp::query_notes(&state, &auth, folder, filter, &keys, limit).await?)
}

/// `POST …/notes/{id}/move` `{ to }` → `{ id, links }` (`mcp::move_note`); other `POST`s on a
/// note are not routes.
async fn move_note(
    State(state): State<Shared>,
    Extension(auth): Extension<AgentAuth>,
    UrlPath(id): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let Some(id) = id.strip_suffix("/move").filter(|note| !note.is_empty()) else {
        return Err(ApiError::not_found("Not found"));
    };
    mcp::require_write(&auth)?;
    let body = json_body(body)?;
    let to = required_str(&body, "to")?;
    Ok(Json(mcp::move_note(&state, &auth, id, to).await?))
}

/// `PATCH …/notes/{id}/frontmatter` `{ set?, unset?, expectedContentHash }` → `{ id, contentHash }`
/// (`mcp::patch_frontmatter`).
async fn patch_frontmatter(
    State(state): State<Shared>,
    Extension(auth): Extension<AgentAuth>,
    UrlPath(id): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ToolError> {
    let Some(id) = id
        .strip_suffix("/frontmatter")
        .filter(|note| !note.is_empty())
    else {
        return Err(ApiError::not_found("Not found").into());
    };
    mcp::require_write(&auth)?;
    let body = json_body(body)?;
    let set = match body.get("set") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(map)) => map.clone(),
        Some(_) => return Err(ApiError::bad_request("\"set\" must be an object").into()),
    };
    let unset: Vec<String> = match body.get("unset") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(keys)) if keys.iter().all(Value::is_string) => keys
            .iter()
            .filter_map(|k| k.as_str().map(str::to_string))
            .collect(),
        Some(_) => return Err(ApiError::bad_request("\"unset\" must be a list of strings").into()),
    };
    let expected = expected_hash(&body)?.ok_or_else(|| {
        ApiError::bad_request("\"expectedContentHash\" is required: read the note first")
    })?;
    let hash = mcp::patch_frontmatter(&state, &auth, id, &set, &unset, expected).await?;
    Ok(Json(json!({ "id": id, "contentHash": hash })))
}

async fn task(
    State(state): State<Shared>,
    Extension(auth): Extension<AgentAuth>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    mcp::require_write(&auth)?;
    let body = json_body(body)?;
    let content = body
        .get("content")
        .and_then(Value::as_str)
        .filter(|c| !c.trim().is_empty())
        .ok_or_else(|| ApiError::bad_request("Missing \"content\" in request body"))?;
    let note = body.get("noteId").and_then(Value::as_str);
    bounded(mcp::create_task(&state, &auth, content, note).await?)
}

/// `GET /api/agent/versions?id=&before=&limit=` (`mcp::list_versions`; a `limit` outside 1–100
/// is a 400, as the MCP tool's).
async fn versions(
    State(state): State<Shared>,
    Extension(auth): Extension<AgentAuth>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<Value>, ApiError> {
    let id = params
        .get("id")
        .map(String::as_str)
        .filter(|id| !id.trim().is_empty())
        .ok_or_else(|| ApiError::bad_request("Missing \"id\" (the note) in the query"))?;
    let before = params
        .get("before")
        .map(|before| {
            before
                .trim()
                .parse::<i64>()
                .map_err(|_| ApiError::bad_request("\"before\" must be an integer"))
        })
        .transpose()?;
    let limit = params
        .get("limit")
        .map(|limit| {
            limit
                .trim()
                .parse()
                .ok()
                .filter(|l| (1..=mcp::MAX_VERSIONS).contains(l))
                .ok_or_else(|| ApiError::bad_request("\"limit\" must be an integer from 1 to 100"))
        })
        .transpose()?;
    bounded(mcp::list_versions(&state, &auth, id, before, limit).await?)
}

/// `POST …/versions/{version}/restore` `{ id, expectedContentHash }` → `{ id, contentHash,
/// version }` (`mcp::restore_version`).
async fn restore(
    State(state): State<Shared>,
    Extension(auth): Extension<AgentAuth>,
    UrlPath(version): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ToolError> {
    mcp::require_write(&auth)?;
    let body = json_body(body)?;
    let id = required_str(&body, "id")?;
    let expected = expected_hash(&body)?.ok_or_else(|| {
        ApiError::bad_request("\"expectedContentHash\" is required: read the note first")
    })?;
    let version = history::version_id(&version)?;
    Ok(Json(
        mcp::restore_version(&state, &auth, id, version, expected).await?,
    ))
}

fn store(state: &AppState) -> Result<&Store, ApiError> {
    state.store().ok_or_else(|| {
        ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "Agent tokens need a data dir (fluffmind.db)",
        )
    })
}

/// `{ agentEnabled, tokens }`, as Node's `GET /api/workspaces/agent`.
fn agent_status(store: &Store, vault: &str) -> Result<Json<Value>, ApiError> {
    Ok(Json(json!({
        "agentEnabled": store.agent_enabled(vault)?,
        "tokens": store.agent_tokens(Some(vault))?,
    })))
}

/// A vault an agent switch or token may name: a local one, or a remote server's vault
/// `<server>~<vault>` in its last list, where this instance relays (card A10).
fn known_vault(state: &AppState, vault: &str) -> Result<(), ApiError> {
    if !vault.contains('~') {
        return crate::server::vault(state, vault).map(|_| ());
    }
    let listed = state.remotes_on()
        && state
            .store()
            .is_some_and(|store| crate::remote::listed(store, vault));
    match listed {
        true => Ok(()),
        false => Err(ApiError::not_found("Unknown vault")),
    }
}

async fn status(
    State(state): State<Shared>,
    UrlPath(vault): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    known_vault(&state, &vault)?;
    agent_status(store(&state)?, &vault)
}

/// App-wide Settings → Agents (card A4): `{ desktop, vaults: [{ id, name, agentEnabled, role }] }`,
/// the local vaults the caller owns (every one for the solo owner and team admins), in
/// `fluffmind.toml` order. `desktop`: a switch also connects the command line (`CliLink`).
/// Where this instance relays to remote servers, then each server's vaults (card A10), with
/// `role` the device's there and `server: { id, name, … }`.
async fn owned_vaults(
    State(state): State<Shared>,
    member: Option<Extension<Member>>,
) -> Result<Json<Value>, ApiError> {
    let store = store(&state)?;
    let mut vaults = Vec::new();
    for entry in state.vault_entries() {
        let role = match (&state.team, &member) {
            (Some(team), Some(Extension(m))) => team.store.role(m, &entry.id),
            _ => Some(Role::Owner),
        };
        if role != Some(Role::Owner) {
            continue;
        }
        vaults.push(json!({
            "agentEnabled": store.agent_enabled(&entry.id)?,
            "name": entry.name.as_deref().unwrap_or(&entry.id),
            "id": entry.id,
            "role": Role::Owner,
        }));
    }
    if state.remotes_on() {
        for vault in crate::remote::stored(store) {
            let id = vault["id"].as_str().unwrap_or_default();
            vaults.push(json!({
                "agentEnabled": store.agent_enabled(id)?,
                "name": vault["name"],
                "id": id,
                "role": vault["role"],
                "server": vault["server"],
            }));
        }
    }
    Ok(Json(
        json!({ "desktop": state.cli_link().is_some(), "vaults": vaults }),
    ))
}

async fn enable(
    State(state): State<Shared>,
    UrlPath(vault): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    known_vault(&state, &vault)?;
    let enabled = json_body(body)?
        .get("agentEnabled")
        .and_then(Value::as_bool)
        .ok_or_else(|| ApiError::bad_request("\"agentEnabled\" boolean is required"))?;
    let store = store(&state)?;
    store.set_agent_enabled(&vault, enabled)?;
    if let Some(link) = state.cli_link() {
        let service = state.agent_service().is_some_and(|s| s.on());
        let linked = match enabled {
            true => link.connect(store, &vault, service),
            false => link.disconnect(store, &vault),
        };
        if let Err(e) = linked {
            // A switch that did not connect the command line stays off.
            store.set_agent_enabled(&vault, false)?;
            return Err(ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e));
        }
    }
    agent_status(store, &vault)
}

/// The command line's credential for this desktop instance (ADR-034 § 8, PRD-052 § 2, card A4):
/// no token to copy, the vault's switch issues and stores it.
#[derive(Clone, Debug)]
pub struct CliLink {
    /// This instance's loopback origin (`http://127.0.0.1:8788`), the credential's key.
    pub origin: String,
    /// The user's `<config dir>/fluffmind/credentials.toml` (`cli::credentials_file`).
    pub credentials: std::path::PathBuf,
    /// The token's name: `cli@<hostname>`.
    pub name: String,
}

/// One `credentials.toml` edit at a time (two switches flipped at once).
// shortcut: in-process only; another process (`fluffmind agent login`, a second instance) may
// write the file between our read and our atomic rename: worst case one lost entry and an
// orphan token (revoked by the next switch off). The agent service switch (A5) writes it
// through `CliLink` too; move to a file lock when the outbox (A7) also writes it.
static CREDENTIALS_EDIT: Mutex<()> = Mutex::new(());

impl CliLink {
    /// `cli@<hostname>` (at most 100 characters, as a token name).
    pub async fn token_name() -> String {
        let host = crate::remote::hostname(96)
            .await
            .unwrap_or_else(|| "this-computer".into());
        format!("cli@{host}")
    }

    /// Issues a write token named `name` for `vault` (agent access on) and stores it for
    /// `origin`. Earlier `name` tokens of the vault are revoked; any other token (one the user
    /// gave `agent login` by hand, maybe used elsewhere) stays live. The new one is revoked
    /// again if the file cannot be written. `service`: an agent service is registered (A5).
    pub fn connect(&self, store: &Store, vault: &str, service: bool) -> Result<(), String> {
        let _edit = CREDENTIALS_EDIT.lock().unwrap_or_else(|e| e.into_inner());
        store
            .revoke_agent_tokens_named(vault, &self.name)
            .map_err(|e| e.1)?;
        let (_, token) = store
            .create_agent_token(vault, &self.name, Role::Write, None)
            .map_err(|e| e.1)?;
        let stored =
            crate::cli::put_credential(&self.credentials, &self.origin, vault, &token, service);
        if let Err(e) = stored {
            let _ = store.revoke_agent_secret(vault, &token);
            return Err(e);
        }
        Ok(())
    }

    /// Marks this origin's entries `service = on` (the agent service switch, card A5).
    pub fn mark_service(&self, on: bool) -> Result<(), String> {
        let _edit = CREDENTIALS_EDIT.lock().unwrap_or_else(|e| e.into_inner());
        crate::cli::mark_service(&self.credentials, &self.origin, on)
    }

    /// Revokes every live `name` token of `vault` (even after `agent logout` dropped its entry)
    /// and removes `vault`'s entry for `origin` when it holds one of them; other entries stay.
    pub fn disconnect(&self, store: &Store, vault: &str) -> Result<(), String> {
        let _edit = CREDENTIALS_EDIT.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(token) = crate::cli::find_credential(&self.credentials, &self.origin, vault)? {
            if store
                .agent_token_named(vault, &token, &self.name)
                .map_err(|e| e.1)?
            {
                crate::cli::remove_credential(&self.credentials, &self.origin, vault)?;
            }
        }
        store
            .revoke_agent_tokens_named(vault, &self.name)
            .map_err(|e| e.1)?;
        Ok(())
    }
}

/// The row of the new token plus `token`, its plaintext: the only time it is shown. In team
/// mode it belongs to the signed-in owner (the core's bearer is nobody: 403).
async fn create_token(
    State(state): State<Shared>,
    UrlPath(vault): UrlPath<String>,
    member: Option<Extension<Member>>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    known_vault(&state, &vault)?;
    let by = match (&state.team, member) {
        (Some(_), Some(Extension(member))) => Some(member.id),
        (Some(_), None) => {
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                "Agent tokens belong to an account: sign in",
            ))
        }
        (None, _) => None,
    };
    let body = json_body(body)?;
    let name = body
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if !(1..=100).contains(&name.chars().count()) || name.chars().any(char::is_control) {
        return Err(ApiError::bad_request(
            "Token name is required (1 to 100 characters)",
        ));
    }
    let scope = match body.get("scope").and_then(Value::as_str) {
        Some("read") => Role::Read,
        Some("write") => Role::Write,
        _ => return Err(ApiError::bad_request("Scope must be \"read\" or \"write\"")),
    };
    let (mut row, token) = store(&state)?.create_agent_token(&vault, name, scope, by)?;
    row["token"] = token.into();
    Ok(Json(row))
}

async fn revoke_token(
    State(state): State<Shared>,
    UrlPath((vault, id)): UrlPath<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    known_vault(&state, &vault)?;
    if !store(&state)?.revoke_agent_token(Some(&vault), &id)? {
        return Err(ApiError::not_found("Agent token not found for this vault"));
    }
    Ok(Json(json!({ "ok": true })))
}

// --- `fluffmind token` -----------------------------------------------------------------------
// The owner's way to hand out tokens before the UI-9 Agents screen: the data dir's
// `fluffmind.db`, edited in place (a running server sees changes at once).

/// `fluffmind token create`: turns agent access on for `vault` and returns a new token (shown
/// once). Team mode needs `user`, the email of an active account that owns the vault: the
/// token acts for it (a token with no issuer opens nothing there).
pub fn issue(
    data_dir: &Path,
    vault: &str,
    scope: Role,
    name: &str,
    user: Option<&str>,
) -> Result<String, String> {
    let name = name.trim();
    if !(1..=100).contains(&name.chars().count()) || name.chars().any(char::is_control) {
        return Err("--name must have 1 to 100 characters".into());
    }
    check_vault(data_dir, vault)?;
    let store = Store::open(data_dir)?;
    let by = match (load_auth(data_dir)?, user) {
        (Auth::Users, Some(email)) => {
            let member = match store.account(email.trim()).map_err(|e| e.1)? {
                Some((member, false)) => member,
                _ => return Err(format!("No active account {email}")),
            };
            if store.role(&member, vault) != Some(Role::Owner) {
                return Err(format!("{email} does not own vault \"{vault}\""));
            }
            Some(member.id)
        }
        (Auth::Users, None) => {
            return Err("Team mode: pass --user <email> of an account that owns the vault".into())
        }
        (_, Some(_)) => return Err("--user is for team mode (auth mode \"users\")".into()),
        (_, None) => None,
    };
    store.set_agent_enabled(vault, true).map_err(|e| e.1)?;
    let (_, token) = store
        .create_agent_token(vault, name, scope, by)
        .map_err(|e| e.1)?;
    Ok(token)
}

/// `vault` is an id of the data dir's `fluffmind.toml`, or a remote server's vault
/// `<server>~<vault>` in its last list (card A10: the desktop relays its agents' calls).
fn check_vault(data_dir: &Path, vault: &str) -> Result<(), String> {
    if vault.contains('~') {
        // As `AppState::remotes_on`, from the data dir (the bind address is `serve`'s, unknown
        // here): only a solo instance without `[forward_auth]` relays.
        let relays = !matches!(load_auth(data_dir)?, Auth::Users)
            && crate::config::load_forward_auth(data_dir)?.is_none();
        if !relays {
            return Err(format!(
                "Vault \"{vault}\" is a remote server's: only a solo desktop instance (no team mode, no [forward_auth]) relays agents to it"
            ));
        }
        return match crate::remote::listed(&Store::open(data_dir)?, vault) {
            true => Ok(()),
            false => Err(format!(
                "Unknown remote vault \"{vault}\": add its server in Settings → Servers, then use an id it lists (<server>~<vault>)"
            )),
        };
    }
    let vaults: Vec<String> = load_entries(data_dir)?.into_iter().map(|e| e.id).collect();
    // No `[[vaults]]`: `serve --vault <folder>` serves it as `default`.
    let known = match vaults.is_empty() {
        true => vault == DEFAULT_VAULT_ID,
        false => vaults.iter().any(|v| v == vault),
    };
    match known {
        true => Ok(()),
        false => Err(format!(
            "Unknown vault \"{vault}\": use an id of fluffmind.toml ({})",
            match vaults.is_empty() {
                true => DEFAULT_VAULT_ID.to_string(),
                false => vaults.join(", "),
            }
        )),
    }
}

/// `fluffmind agent login --desktop` (card A4): what the vault's switch does on a desktop, for
/// one vault of this data dir: agent access on, `cli@<hostname>` issued and stored for
/// `link.origin`. A team-mode instance uses `agent login --server` with a token instead.
pub fn link_desktop(data_dir: &Path, vault: &str, link: &CliLink) -> Result<(), String> {
    check_vault(data_dir, vault)?;
    if matches!(load_auth(data_dir)?, Auth::Users) {
        return Err(
            "Team mode: an owner creates a token in Settings → Agents, then `fluffmind agent login --server <origin> --vault <id>`".into(),
        );
    }
    let store = Store::open(data_dir)?;
    store.set_agent_enabled(vault, true).map_err(|e| e.1)?;
    link.connect(&store, vault, crate::service::registered())
        .inspect_err(|_| {
            // As the switch: a vault the command line could not reach stays off.
            let _ = store.set_agent_enabled(vault, false);
        })
}

/// `fluffmind token list`: the token rows (never a secret or a hash).
pub fn list(data_dir: &Path, vault: Option<&str>) -> Result<Vec<Value>, String> {
    Store::open(data_dir)?.agent_tokens(vault).map_err(|e| e.1)
}

/// `fluffmind token revoke`: `false` when no token has that id.
pub fn revoke(data_dir: &Path, id: &str) -> Result<bool, String> {
    Store::open(data_dir)?
        .revoke_agent_token(None, id.trim())
        .map_err(|e| e.1)
}

/// Unix seconds → `YYYY-MM-DDTHH:MM:SS.000Z`, the `Date.toISOString()` shape Node answered.
pub(crate) fn iso(secs: i64) -> String {
    // Days to civil date (H. Hinnant's algorithm), proleptic Gregorian, UTC.
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.000Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_dates_match_to_iso_string() {
        assert_eq!(iso(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso(951_782_400), "2000-02-29T00:00:00.000Z");
        assert_eq!(iso(1_700_000_000), "2023-11-14T22:13:20.000Z");
        assert_eq!(iso(-1), "1969-12-31T23:59:59.000Z");
    }

    #[test]
    fn a_remote_vault_token_needs_a_relaying_instance() {
        let dir = tempfile::tempdir().unwrap();
        let unknown = check_vault(dir.path(), "srv~notes").unwrap_err();
        assert!(unknown.contains("Unknown remote vault"), "{unknown}");
        std::fs::write(
            dir.path().join("fluffmind.toml"),
            "[auth]\nmode = \"users\"\n",
        )
        .unwrap();
        let team = check_vault(dir.path(), "srv~notes").unwrap_err();
        assert!(team.contains("only a solo desktop instance"), "{team}");
    }

    #[test]
    fn a_token_gets_its_rate_per_window() {
        let agents = Agents::default();
        let start = Instant::now();
        for _ in 0..RATE_PER_MINUTE {
            assert_eq!(agents.allow("a", start), Ok(()));
        }
        assert_eq!(agents.allow("a", start), Err(WINDOW));
        assert_eq!(agents.allow("b", start), Ok(()), "per token");
        assert_eq!(agents.allow("a", start + WINDOW), Ok(()), "a new window");
    }

    #[test]
    fn only_bearer_agent_tokens_are_read() {
        let headers = |value: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(header::AUTHORIZATION, value.parse().unwrap());
            headers
        };
        assert_eq!(
            bearer(&headers("Bearer fm_agent_ab_cd")),
            Some("fm_agent_ab_cd")
        );
        assert_eq!(bearer(&headers("bearer  fm_agent_x ")), Some("fm_agent_x"));
        assert_eq!(bearer(&headers("Bearer core-token")), None);
        assert_eq!(bearer(&headers("Basic fm_agent_x")), None);
        assert_eq!(bearer(&HeaderMap::new()), None);
    }

    #[test]
    fn tokens_are_hash_only_per_vault_and_revocable() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        assert!(
            store
                .create_agent_token("v", "n", Role::Read, None)
                .is_err(),
            "off"
        );
        store.set_agent_enabled("v", true).unwrap();
        let (row, token) = store
            .create_agent_token("v", "cursor", Role::Write, None)
            .unwrap();
        assert!(
            token.starts_with(TOKEN_PREFIX) && token.len() == 9 + 8 + 1 + 48,
            "{token}"
        );
        assert_eq!(row["tokenPrefix"], token[9..17]);
        assert_eq!(row["revokedAt"], Value::Null);
        // Only the hash is stored.
        let stored: String = store
            .conn()
            .query_row("SELECT hash FROM agent_token", [], |r| r.get(0))
            .unwrap();
        assert_eq!(stored, token_key(&token));

        let found = store.resolve_agent_token(&token).unwrap().unwrap();
        assert_eq!((found.vault.as_str(), found.scope), ("v", Role::Write));
        assert!(store
            .resolve_agent_token("fm_agent_forged")
            .unwrap()
            .is_none());
        let id = row["id"].as_str().unwrap();
        assert!(
            !store.revoke_agent_token(Some("other"), id).unwrap(),
            "another vault's"
        );
        assert!(!store.revoke_agent_token(None, "nope").unwrap());
        assert!(store.revoke_agent_token(Some("v"), id).unwrap());
        assert!(
            store.resolve_agent_token(&token).unwrap().is_none(),
            "revoked"
        );
        assert_eq!(
            store.agent_tokens(Some("v")).unwrap().len(),
            1,
            "kept, marked revoked"
        );
        assert_eq!(store.agent_tokens(Some("w")).unwrap().len(), 0);
        assert_eq!(store.agent_tokens(None).unwrap()[0]["vault"], "v");
    }
}
