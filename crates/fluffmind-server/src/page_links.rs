//! Public read-only links to one HTML page (ADR-033 § Public link, PRD-051 share; H10, H11a,
//! H13a, H15b). Two tables of `fluffmind.db`: `page_link` (a 32-byte token stored as its
//! SHA-256, never in plain) and `page_view` (single-use view ids, 5 minutes).
//!
//! The page never runs at a URL that holds the token: `GET /s/{token}` is a wrapper with no
//! script, which mints a view id and frames `GET /s/v/{view id}`; the first `GET` of that id
//! consumes it. Both are public in every mode and never touch a session. Nothing here writes a
//! vault file.
//!
//! Owners: `GET|POST /api/vaults/{vault}/pages/links`, `DELETE …/links/{id}` (not a device
//! route, not relayed). A link stops answering while its creator does not own the vault (team
//! mode), and is revoked when a folder holding its page moves or is deleted in the app.

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::body::{Body, Bytes};
use axum::extract::rejection::BytesRejection;
use axum::extract::{Path as UrlPath, Request, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get};
use axum::{Extension, Json, Router};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};

use crate::auth::{client_key, random_token, token_key, unix_now, Store};
use crate::forward::client_ip;
use crate::pages::{self, MAX_PAGE};
use crate::server::{json_body, required_str, ApiError, AppState, Shared};
use crate::team::{db, Member, Role};
use crate::vault::read_page;

/// Per client address (maintainer, 2026-12-23): views (mints) and failed lookups a minute.
/// Their own counters: neither touches the login limiter.
const VIEWS_PER_MINUTE: usize = 30;
const FAILURES_PER_MINUTE: usize = 10;
const WINDOW: Duration = Duration::from_secs(60);
/// Bounds the memory a flood of client addresses can take.
const MAX_CLIENTS: usize = 10_000;

const VIEW_TTL: i64 = 5 * 60;
const DAY: i64 = 24 * 3600;
const DEFAULT_DAYS: i64 = 7;
const MAX_DAYS: i64 = 30;

const WRAPPER: &str = include_str!("page_link.html");
/// The wrapper loads nothing but the frame, and runs no script.
const WRAPPER_CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; frame-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

const ROBOTS: HeaderName = HeaderName::from_static("x-robots-tag");

// --- Limits ----------------------------------------------------------------------------------

/// At most `max` hits per key in any `WINDOW`.
struct PerMinute {
    max: usize,
    hits: Mutex<HashMap<String, VecDeque<Instant>>>,
}

impl PerMinute {
    fn new(max: usize) -> Self {
        Self {
            max,
            hits: Mutex::default(),
        }
    }

    /// Counts one hit of `key`, or says how long it must wait.
    fn take(&self, key: &str, now: Instant) -> Result<(), Duration> {
        let mut all = self.hits.lock().unwrap_or_else(|e| e.into_inner());
        if all.len() >= MAX_CLIENTS && !all.contains_key(key) {
            all.retain(|_, hits| hits.back().is_some_and(|last| *last + WINDOW > now));
            if all.len() >= MAX_CLIENTS {
                all.clear();
            }
        }
        let hits = all.entry(key.to_string()).or_default();
        while hits.front().is_some_and(|t| *t + WINDOW <= now) {
            hits.pop_front();
        }
        match hits.front() {
            Some(oldest) if hits.len() >= self.max => Err(*oldest + WINDOW - now),
            _ => {
                hits.push_back(now);
                Ok(())
            }
        }
    }

    /// Takes back the latest hit of `key`.
    fn give_back(&self, key: &str) {
        let mut all = self.hits.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(hits) = all.get_mut(key) {
            hits.pop_back();
        }
    }
}

pub(crate) struct Limits {
    views: PerMinute,
    failures: PerMinute,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            views: PerMinute::new(VIEWS_PER_MINUTE),
            failures: PerMinute::new(FAILURES_PER_MINUTE),
        }
    }
}

// --- Store -----------------------------------------------------------------------------------

struct Link {
    id: String,
    vault: String,
    path: String,
    created_by: Option<i64>,
    created_at: i64,
    expires_at: Option<i64>,
    /// The vault's folder when the link was made: a vault pointed elsewhere serves none of it.
    root: String,
}

const COLUMNS: &str = "id, vault, path, created_by, created_at, expires_at, root";

fn link(row: &rusqlite::Row) -> rusqlite::Result<Link> {
    Ok(Link {
        id: row.get(0)?,
        vault: row.get(1)?,
        path: row.get(2)?,
        created_by: row.get(3)?,
        created_at: row.get(4)?,
        expires_at: row.get(5)?,
        root: row.get(6)?,
    })
}

impl Store {
    /// Drops expired links (their views go with them) and expired views.
    fn purge_links(&self, now: i64) -> rusqlite::Result<()> {
        let conn = self.conn();
        conn.execute("DELETE FROM page_link WHERE expires_at <= ?1", [now])?;
        conn.execute("DELETE FROM page_view WHERE expires_at <= ?1", [now])?;
        Ok(())
    }

    /// The new link and its token (shown once).
    fn create_link(
        &self,
        (vault, root): (&str, &str),
        path: &str,
        created_by: Option<i64>,
        expires_at: Option<i64>,
        now: i64,
    ) -> Result<(String, String), ApiError> {
        let token = random_token().map_err(server_error)?;
        let id = random_token().map_err(server_error)?[..32].to_string();
        self.purge_links(now).map_err(db)?;
        self.conn()
            .execute(
                "INSERT INTO page_link (id, vault, path, token_key, created_by, created_at, expires_at, root) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![id, vault, path, token_key(&token), created_by, now, expires_at, root],
            )
            .map_err(db)?;
        Ok((id, token))
    }

    fn links(&self, vault: &str, now: i64) -> rusqlite::Result<Vec<Link>> {
        self.purge_links(now)?;
        let conn = self.conn();
        let mut statement = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM page_link WHERE vault = ?1 ORDER BY created_at DESC, id"
        ))?;
        let links = statement.query_map([vault], link)?.collect();
        links
    }

    fn end_link(&self, vault: &str, id: &str) -> rusqlite::Result<bool> {
        self.conn()
            .execute(
                "DELETE FROM page_link WHERE vault = ?1 AND id = ?2",
                [vault, id],
            )
            .map(|n| n > 0)
    }

    /// A folder moved or went away: the links to pages in it are revoked, so that a file later
    /// put at such a path is not published by an old link. `fold` is the vault's one name for
    /// a path (`Vault::fold`); `folder` is the request's, trimmed as the vault reads it.
    pub(crate) fn revoke_links_under(
        &self,
        vault: &str,
        folder: &str,
        fold: impl Fn(&str) -> String,
    ) -> rusqlite::Result<()> {
        let prefix = format!("{}/", fold(folder.trim().trim_matches('/')));
        let now = unix_now();
        for link in self.links(vault, now)? {
            if fold(&link.path).starts_with(&prefix) {
                self.end_link(vault, &link.id)?;
            }
        }
        Ok(())
    }

    fn link_of_token(&self, token: &str, now: i64) -> rusqlite::Result<Option<Link>> {
        self.conn()
            .query_row(
                &format!(
                    "SELECT {COLUMNS} FROM page_link \
                     WHERE token_key = ?1 AND (expires_at IS NULL OR expires_at > ?2)"
                ),
                params![token_key(token), now],
                link,
            )
            .optional()
    }

    fn mint_view(&self, link_id: &str, now: i64) -> Result<String, ApiError> {
        let id = random_token().map_err(server_error)?;
        self.purge_links(now).map_err(db)?;
        self.conn()
            .execute(
                "INSERT INTO page_view (key, link_id, expires_at) VALUES (?1, ?2, ?3)",
                params![token_key(&id), link_id, now + VIEW_TTL],
            )
            .map_err(db)?;
        Ok(id)
    }

    /// The link of the live view `id`; `consume` spends the id (one statement, so it opens one
    /// page only).
    fn view(&self, id: &str, now: i64, consume: bool) -> rusqlite::Result<Option<Link>> {
        let conn = self.conn();
        let sql = if consume {
            "DELETE FROM page_view WHERE key = ?1 AND expires_at > ?2 RETURNING link_id"
        } else {
            "SELECT link_id FROM page_view WHERE key = ?1 AND expires_at > ?2"
        };
        let Some(link_id) = conn
            .query_row(sql, params![token_key(id), now], |row| {
                row.get::<_, String>(0)
            })
            .optional()?
        else {
            return Ok(None);
        };
        conn.query_row(
            &format!(
                "SELECT {COLUMNS} FROM page_link \
                 WHERE id = ?1 AND (expires_at IS NULL OR expires_at > ?2)"
            ),
            params![link_id, now],
            link,
        )
        .optional()
    }
}

fn server_error(e: String) -> ApiError {
    ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, &e)
}

/// Whether the link still stands: its vault is the folder it was made on, and its creator still
/// vouches for it (the solo owner, or in team mode an active account that owns the vault; a
/// link of the other mode vouches for nothing).
fn vouched(state: &AppState, link: &Link) -> Result<bool, ApiError> {
    let same_folder = crate::server::vault(state, &link.vault)
        .is_ok_and(|vault| vault.root().to_string_lossy() == link.root);
    if !same_folder {
        return Ok(false);
    }
    Ok(match (&state.team, link.created_by) {
        (None, None) => true,
        (Some(team), Some(user)) => team
            .store
            .active_member(user)?
            .is_some_and(|m| team.store.role(&m, &link.vault) == Some(Role::Owner)),
        _ => false,
    })
}

// --- Public routes ---------------------------------------------------------------------------

/// `/s/…`, whatever follows: none of it ever reaches the SPA.
pub(crate) fn is_link_area(path: &str) -> bool {
    path == "/s" || path.starts_with("/s/")
}

/// `/s/{token}` and `/s/v/{view id}` only, one segment each.
pub(crate) fn is_public_path(path: &str) -> bool {
    let Some(rest) = path.strip_prefix("/s/") else {
        return false;
    };
    let segment = |s: &str| !s.is_empty() && !s.contains('/');
    match rest.strip_prefix("v/") {
        Some(id) => segment(id),
        None => rest != "v" && segment(rest),
    }
}

/// On every answer under `/s/`: nothing is cached, indexed or sent as a referrer.
fn private(mut response: Response) -> Response {
    let headers = response.headers_mut();
    for (name, value) in [
        (header::CACHE_CONTROL, "private, no-store"),
        (ROBOTS, "noindex"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

/// The one answer to an unknown, expired, revoked or spent link.
pub(crate) fn not_found(headers: &HeaderMap) -> Response {
    let t = strings(headers);
    let body = format!(r#"<main><h1>{}</h1><p>{}</p></main>"#, t.gone, t.gone_body);
    private(wrapper_page(t, StatusCode::NOT_FOUND, t.gone, &body))
}

/// Over a limit: the same page to a visitor, 429 with `Retry-After`.
fn too_many(headers: &HeaderMap, wait: Duration) -> Response {
    let t = strings(headers);
    let body = format!(r#"<main><h1>{}</h1><p>{}</p></main>"#, t.busy, t.busy_body);
    let mut response = wrapper_page(t, StatusCode::TOO_MANY_REQUESTS, t.busy, &body);
    response
        .headers_mut()
        .insert(header::RETRY_AFTER, HeaderValue::from(wait.as_secs() + 1));
    private(response)
}

struct Strings {
    lang: &'static str,
    label: &'static str,
    gone: &'static str,
    gone_body: &'static str,
    busy: &'static str,
    busy_body: &'static str,
}

const EN: Strings = Strings {
    lang: "en",
    label: "Shared HTML page, sandboxed",
    gone: "Link not available",
    gone_body: "This link does not exist, has expired or was revoked.",
    busy: "Too many requests",
    busy_body: "Wait a minute, then open the link again.",
};

const FR: Strings = Strings {
    lang: "fr",
    label: "Page HTML partagée, isolée",
    gone: "Lien indisponible",
    gone_body: "Ce lien n’existe pas, a expiré ou a été révoqué.",
    busy: "Trop de requêtes",
    busy_body: "Attendez une minute, puis rouvrez le lien.",
};

fn strings(headers: &HeaderMap) -> &'static Strings {
    match crate::auth::language(headers) {
        "fr" => &FR,
        _ => &EN,
    }
}

/// The `--fm-*` tokens with the dark ones following the system: the wrapper runs no script and
/// a stranger has no app theme.
fn tokens() -> String {
    const DARK: &str = r#":root[data-theme="dark"] {"#;
    let tokens = crate::auth::TOKENS;
    match tokens.split_once(DARK).and_then(|(light, rest)| {
        let (dark, after) = rest.split_once("\n}")?;
        Some((light, dark, after))
    }) {
        Some((light, dark, after)) => {
            format!("{light}@media (prefers-color-scheme: dark) {{ :root {{{dark}\n}} }}{after}")
        }
        None => tokens.to_string(),
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// `title` is escaped here, `body` by its caller. The tokens go in first and the body last, so
/// nothing a file name holds is read as a placeholder.
fn wrapper_page(t: &Strings, status: StatusCode, title: &str, body: &str) -> Response {
    let page = WRAPPER
        .replace("{{tokens}}", &tokens())
        .replace("{{lang}}", t.lang);
    let (head, tail) = page.split_once("{{body}}").unwrap_or((&page, ""));
    let html = [&head.replace("{{title}}", &escape(title)), body, tail].concat();
    (
        status,
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CONTENT_SECURITY_POLICY, WRAPPER_CSP),
            (header::X_FRAME_OPTIONS, "DENY"),
        ],
        html,
    )
        .into_response()
}

/// The request's client, as the login limiter names it (trusted proxies included).
fn client(state: &AppState, request: &Request) -> String {
    client_ip(
        state.forward.as_ref(),
        request.extensions(),
        request.headers(),
    )
    .map_or("unknown".into(), client_key)
}

/// The database of an instance that has links: none on an open one (the card: 404).
fn link_store(state: &AppState) -> Option<&Store> {
    state.store().filter(|_| !state.open_off_loopback())
}

/// The page file of `link`, within the cap; `None` when it is gone or its vault is.
async fn page_of(state: &AppState, link: &Link) -> Option<(std::fs::File, u64)> {
    let vault = crate::server::vault(state, &link.vault).ok()?;
    let (file, meta) = vault.open_page(&link.path).await.ok()?;
    let size = meta.len();
    (size <= MAX_PAGE).then_some((file, size))
}

/// Looks a link up behind the failed-lookup limit: a slot is taken before the lookup (so
/// parallel guesses cannot pass it) and given back when the lookup finds a link.
#[allow(clippy::result_large_err)]
fn lookup(
    state: &AppState,
    request: &Request,
    find: impl FnOnce(&Store) -> rusqlite::Result<Option<Link>>,
) -> Result<Link, Response> {
    let headers = request.headers();
    let Some(store) = link_store(state) else {
        return Err(not_found(headers));
    };
    let key = client(state, request);
    if let Err(wait) = state.links.failures.take(&key, Instant::now()) {
        return Err(too_many(headers, wait));
    }
    let found = find(store)
        .map_err(db)
        .and_then(|link| match link {
            Some(link) if vouched(state, &link)? => Ok(Some(link)),
            _ => Ok(None),
        })
        .map_err(|e| private(e.into_response()))?;
    let Some(link) = found else {
        return Err(not_found(headers));
    };
    state.links.failures.give_back(&key);
    Ok(link)
}

/// `GET /s/{token}`: the label, then the frame on a view id of its own. `HEAD` mints none.
async fn wrapper(
    State(state): State<Shared>,
    UrlPath(token): UrlPath<String>,
    request: Request,
) -> Response {
    let link = match lookup(&state, &request, |store| {
        store.link_of_token(&token, unix_now())
    }) {
        Ok(link) => link,
        Err(refused) => return refused,
    };
    if page_of(&state, &link).await.is_none() {
        return not_found(request.headers());
    }
    let t = strings(request.headers());
    let name = link.path.rsplit('/').next().unwrap_or(&link.path);
    let src = match (request.method() == Method::HEAD, link_store(&state)) {
        (false, Some(store)) => {
            if let Err(wait) = state
                .links
                .views
                .take(&client(&state, &request), Instant::now())
            {
                return too_many(request.headers(), wait);
            }
            match store.mint_view(&link.id, unix_now()) {
                Ok(id) => format!("/s/v/{id}"),
                Err(e) => return private(e.into_response()),
            }
        }
        _ => String::new(),
    };
    let name_html = escape(name);
    let body = format!(
        r#"<header><strong>{name_html}</strong> · {label}</header><iframe title="{name_html}" sandbox="allow-scripts allow-forms allow-downloads" allow="" referrerpolicy="no-referrer" src="{src}"></iframe>"#,
        label = t.label,
    );
    private(wrapper_page(t, StatusCode::OK, name, &body))
}

/// `GET /s/v/{view id}`: the page, once, with ADR-033's headers. `HEAD` spends nothing.
async fn frame(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
    request: Request,
) -> Response {
    let head = request.method() == Method::HEAD;
    let link = match lookup(&state, &request, |store| store.view(&id, unix_now(), !head)) {
        Ok(link) => link,
        Err(refused) => return refused,
    };
    let Some((file, size)) = page_of(&state, &link).await else {
        return not_found(request.headers());
    };
    // `HEAD` spends nothing and takes no rate slot, so it must not read the page either.
    if head {
        let length = [(header::CONTENT_LENGTH, HeaderValue::from(size))];
        return private((pages::HEADERS, length, Body::empty()).into_response());
    }
    let raw = match read_page(file, size).await {
        Ok(raw) => raw,
        Err(e) => return private(ApiError::from(e).into_response()),
    };
    private((pages::HEADERS, Body::from(raw)).into_response())
}

// --- Owner routes ----------------------------------------------------------------------------

/// The database for the owner routes; an open instance has none of them (404).
fn owner_store<'a>(state: &'a AppState, vault: &str) -> Result<&'a Store, ApiError> {
    let store = link_store(state).ok_or_else(|| ApiError::not_found("Not found"))?;
    crate::server::vault(state, vault)?;
    Ok(store)
}

fn row(state: &AppState, link: &Link) -> Result<Value, ApiError> {
    Ok(json!({
        "id": link.id,
        "path": link.path,
        "createdAt": link.created_at,
        "expiresAt": link.expires_at,
        // False while its creator does not own the vault: it answers 404.
        "active": vouched(state, link)?,
    }))
}

async fn list(
    State(state): State<Shared>,
    UrlPath(vault): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    let store = owner_store(&state, &vault)?;
    let links = store.links(&vault, unix_now()).map_err(db)?;
    let links: Vec<Value> = links
        .iter()
        .map(|link| row(&state, link))
        .collect::<Result<_, _>>()?;
    Ok(Json(json!({ "links": links })))
}

/// `"7d"` (the default) to `"30d"`, or `"never"`: until revoked. Seconds, `None` for never.
fn lifetime(body: &Value) -> Result<Option<i64>, ApiError> {
    let bad = || ApiError::bad_request("\"expiry\" must be \"1d\" to \"30d\", or \"never\"");
    let days = match body.get("expiry") {
        None => DEFAULT_DAYS,
        Some(value) => match value.as_str().ok_or_else(bad)? {
            "never" => return Ok(None),
            text => text
                .strip_suffix('d')
                .filter(|n| n.bytes().all(|b| b.is_ascii_digit()))
                .and_then(|n| n.parse().ok())
                .filter(|n| (1..=MAX_DAYS).contains(n))
                .ok_or_else(bad)?,
        },
    };
    Ok(Some(days * DAY))
}

/// `POST /api/vaults/{vault}/pages/links` `{ path, expiry? }` → 201 the link and its URL path
/// (`link`, the only time the token is answered).
async fn create(
    State(state): State<Shared>,
    UrlPath(vault_id): UrlPath<String>,
    member: Option<Extension<Member>>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let store = owner_store(&state, &vault_id)?;
    // Team mode: a link is its creator's; the instance token names no account.
    let created_by = match (&state.team, member) {
        (Some(_), Some(Extension(member))) => Some(member.id),
        (Some(_), None) => {
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                "Sign in as an owner of this vault to create a link",
            ))
        }
        (None, _) => None,
    };
    let body = json_body(body)?;
    let path = required_str(&body, "path")?.trim();
    let lifetime = lifetime(&body)?;
    let vault = crate::server::vault(&state, &vault_id)?;
    let (_, meta) = vault.open_page(path).await?;
    if meta.len() > MAX_PAGE {
        return Err(pages::too_large());
    }
    let now = unix_now();
    let expires_at = lifetime.map(|seconds| now + seconds);
    let root = vault.root().to_string_lossy();
    let (id, token) = store.create_link((&vault_id, &root), path, created_by, expires_at, now)?;
    Ok((
        StatusCode::CREATED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({
            "id": id,
            "path": path,
            "createdAt": now,
            "expiresAt": expires_at,
            "active": true,
            "link": format!("/s/{token}"),
        })),
    )
        .into_response())
}

async fn revoke(
    State(state): State<Shared>,
    UrlPath((vault, id)): UrlPath<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    if !owner_store(&state, &vault)?
        .end_link(&vault, &id)
        .map_err(db)?
    {
        return Err(ApiError::not_found("Unknown link"));
    }
    Ok(Json(json!({ "id": id, "revoked": true })))
}

pub(crate) fn routes() -> Router<Shared> {
    Router::new()
        .route("/s/{token}", get(wrapper))
        .route("/s/v/{id}", get(frame))
        .route("/api/vaults/{vault}/pages/links", get(list).post(create))
        .route("/api/vaults/{vault}/pages/links/{id}", delete(revoke))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_two_shapes_are_public() {
        for path in ["/s/abc", "/s/v/abc"] {
            assert!(is_public_path(path), "{path}");
        }
        for path in [
            "/s", "/s/", "/s/v", "/s/v/", "/s/a/b", "/s/a/", "/s/v/a/b", "/s/v/a/", "/sa", "/v/a",
        ] {
            assert!(!is_public_path(path), "{path}");
        }
    }

    #[test]
    fn a_window_slides_and_says_how_long_to_wait() {
        let limit = PerMinute::new(2);
        let start = Instant::now();
        assert!(limit.take("a", start).is_ok());
        assert!(limit.take("a", start + Duration::from_secs(10)).is_ok());
        assert_eq!(
            limit.take("a", start + Duration::from_secs(20)),
            Err(Duration::from_secs(40))
        );
        assert!(limit.take("b", start).is_ok(), "one client only");
        assert!(limit.take("a", start + WINDOW).is_ok());
        limit.give_back("a");
        assert!(limit.take("a", start + WINDOW).is_ok());
    }

    #[test]
    fn expiry_is_a_choice() {
        let of = |expiry: Value| lifetime(&json!({ "expiry": expiry })).ok();
        assert_eq!(lifetime(&json!({})).ok(), Some(Some(7 * DAY)));
        assert_eq!(of(json!("1d")), Some(Some(DAY)));
        assert_eq!(of(json!("30d")), Some(Some(30 * DAY)));
        assert_eq!(of(json!("never")), Some(None));
        for bad in [
            json!("31d"),
            json!("0d"),
            json!("+1d"),
            json!("d"),
            json!("7"),
            json!("forever"),
            json!(7),
            json!(null),
        ] {
            assert_eq!(of(bad.clone()), None, "{bad}");
        }
    }

    #[test]
    fn the_wrapper_tokens_follow_the_system_theme() {
        let css = tokens();
        assert!(css.contains("@media (prefers-color-scheme: dark) { :root {"));
        assert!(!css.contains(r#"data-theme="dark""#));
    }
}
