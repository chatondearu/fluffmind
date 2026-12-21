//! MCP (PLAN-043 R6): the 7 tools of the Node server (`apps/web/server/mcp/server.ts`), same
//! names and input schemas, plus agent API 2's (PRD-052 § 1: `contentHash` on read, a
//! conditional `write_note`, `create_note`, `patch_frontmatter`, `query_notes`, `move_note`)
//! and agent API 3's (ADR-036 § 10: `list_versions`, `restore_version`), over streamable HTTP
//! at `/api/mcp` (an agent token, `agent.rs`; stateless, as Node) and over stdio
//! (`fluffmind mcp --vault …`, write scope, no token).
//!
//! The tool functions here also serve the agent REST API (`agent.rs`). Every one goes
//! through the vault (`vault.rs`): its path guards (no `..`, no absolute path, no symlink out
//! of the root), content roots and size caps, and the parser, which never runs frontmatter
//! (`---js` is not evaluated) and caps its depth and size. Writes need a `write` scope; tool
//! outputs are capped at `MAX_OUTPUT`.

use std::sync::Arc;

use axum::http::request::Parts;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    JsonObject, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde_json::{json, Map, Value};

use crate::agent::AgentAuth;
use crate::history;
use crate::index::MAX_NOTE_BYTES;
use crate::server::{self, ApiError, AppState, Config, Shared, BODY_LIMIT};
use crate::snapshot::{Actor, Author, Via};
use crate::team::Role;
use crate::templates::{render, without_foam_template, Moment};
use crate::vault::{content_hash, Save, VaultError, STALE};

/// The largest tool answer (pretty JSON text): a bigger graph or note is an error to narrow.
pub const MAX_OUTPUT: usize = 1024 * 1024;
/// The most rows of a `query_notes` answer (and its default).
pub const MAX_QUERY: usize = 1000;
/// The note bytes one `query_notes` re-reads at most: past it the answer is `truncated`.
const QUERY_BYTES: usize = 64 * 1024 * 1024;
const MAX_ERROR: usize = 4096;
const DEFAULT_TASK_NOTE: &str = "inbox/tasks";
pub(crate) const READ_ONLY: &str =
    "This agent token is read-only: create a write-scoped token to modify notes.";
const INSTRUCTIONS: &str = "Fluffmind vault MCP server. Notes are markdown files in a vault.
Use search_notes or query_notes to find notes, read_note for full content, write_note to persist changes.
Send the contentHash you read as expected_content_hash so a change you did not read is never overwritten.
Writes go through the same server path as the web UI.";

// --- Tools -------------------------------------------------------------------------------------

pub(crate) fn require_write(auth: &AgentAuth) -> Result<(), ApiError> {
    match auth.scope >= Role::Write {
        true => Ok(()),
        false => Err(ApiError::new(StatusCode::FORBIDDEN, READ_ONLY)),
    }
}

/// `{ id, name, slug, scope, mcpEnabled, contentRoots }` (a vault has no display name yet: its
/// id stands for both).
pub(crate) fn get_workspace(state: &AppState, auth: &AgentAuth) -> Result<Value, ApiError> {
    let entry = state
        .vault_entries()
        .into_iter()
        .find(|e| e.id == auth.vault)
        .ok_or_else(|| ApiError::not_found("Unknown vault"))?;
    Ok(json!({
        "id": entry.id,
        "name": entry.id,
        "slug": entry.id,
        "scope": auth.scope,
        "mcpEnabled": true,
        "contentRoots": entry.content_roots,
    }))
}

/// `[{ id, title }]`: case-insensitive on id and title, `limit` clamped to 1–100.
pub(crate) async fn search_notes(
    state: &AppState,
    auth: &AgentAuth,
    query: &str,
    limit: i64,
) -> Result<Value, ApiError> {
    if query.trim().is_empty() {
        return Ok(json!([]));
    }
    let vault = server::vault(state, &auth.vault)?;
    Ok(json!(vault.search(query.to_string(), limit).await?))
}

/// A tool's failure: an API error, or a write whose `expectedContentHash` the note no longer has
/// (PRD-052 § 1), which carries the hash it has: REST answers `409 { error, reason: "conflict",
/// contentHash }`, MCP names it in the error text.
#[derive(Debug)]
pub(crate) enum ToolError {
    Api(ApiError),
    Stale(String),
}

impl From<ApiError> for ToolError {
    fn from(error: ApiError) -> Self {
        Self::Api(error)
    }
}

impl From<VaultError> for ToolError {
    fn from(error: VaultError) -> Self {
        match error {
            VaultError::Stale(hash) => Self::Stale(hash),
            error => Self::Api(error.into()),
        }
    }
}

impl ToolError {
    fn text(self) -> String {
        match self {
            Self::Api(e) => e.1,
            Self::Stale(hash) => format!("{STALE} (its contentHash is now {hash})"),
        }
    }
}

impl IntoResponse for ToolError {
    fn into_response(self) -> Response {
        match self {
            Self::Api(e) => e.into_response(),
            Self::Stale(hash) => (
                StatusCode::CONFLICT,
                Json(json!({ "error": STALE, "reason": "conflict", "contentHash": hash })),
            )
                .into_response(),
        }
    }
}

/// An `expectedContentHash`: a sha256 hex digest, as the UI's saves check it.
pub(crate) fn content_hash_arg(hash: &str) -> Result<&str, ApiError> {
    match hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        true => Ok(hash),
        false => Err(ApiError::bad_request(
            "\"expectedContentHash\" must be a sha256 hex digest",
        )),
    }
}

/// `{ id, title, frontmatter, content, contentHash }` (content without the frontmatter; the hash
/// of the whole file, for a conditional write).
pub(crate) async fn read_note(
    state: &AppState,
    auth: &AgentAuth,
    id: &str,
) -> Result<Value, ApiError> {
    match server::vault(state, &auth.vault)?.read_note(id).await {
        Ok(read) => Ok(json!({
            "id": read.note.summary.id,
            "title": read.note.summary.title,
            "frontmatter": read.note.summary.frontmatter,
            "content": read.note.content,
            "contentHash": read.content_hash,
        })),
        Err(VaultError::NotFound(_)) => Err(ApiError::not_found(&format!(
            "Note not found: {}",
            id.trim()
        ))),
        Err(e) => Err(e.into()),
    }
}

/// The whole file, frontmatter included, as the UI saves it (no Git on the save path). With
/// `expected`, only over the file of that hash (`409 conflict`, `409 gone`). Returns the hash of
/// the file written.
pub(crate) async fn write_note(
    state: &AppState,
    auth: &AgentAuth,
    id: &str,
    content: &str,
    expected: Option<&str>,
) -> Result<String, ToolError> {
    require_write(auth)?;
    if let Some(hash) = expected {
        content_hash_arg(hash)?;
    }
    let (created, raw) = server::vault(state, &auth.vault)?
        .write_note(id, content, expected, &auth.actor)
        .await?;
    let change = if created { "created" } else { "changed" };
    state.emit_agent(auth, change, Some(id));
    Ok(content_hash(&raw))
}

/// A new note, never over an existing one (`409 exists`): `content` (with `frontmatter`, the
/// body), or the vault's template `template` (a path under its templates folder, `.md`
/// optional) rendered as the SPA renders one, `{{title}}` being the id's last segment.
/// `{ id, contentHash }`.
pub(crate) async fn create_note(
    state: &AppState,
    auth: &AgentAuth,
    id: &str,
    content: Option<&str>,
    frontmatter: Option<&Map<String, Value>>,
    template: Option<&str>,
) -> Result<Value, ApiError> {
    require_write(auth)?;
    let id = id.trim();
    let vault = server::vault(state, &auth.vault)?;
    let rendered;
    let body = match template {
        None => content.unwrap_or(""),
        Some(_) if content.is_some() || frontmatter.is_some() => {
            return Err(ApiError::bad_request(
                "\"template\" excludes \"content\" and \"frontmatter\": patch the note once it exists",
            ))
        }
        Some(template) => {
            let rel = template.trim();
            if rel.is_empty()
                || rel.starts_with('/')
                || rel.contains(['\\', '\0'])
                || rel.split('/').any(|s| matches!(s, "" | "." | ".."))
            {
                return Err(ApiError::bad_request(
                    "\"template\" must be a path under the vault's templates folder, without `..`",
                ));
            }
            let folder = state
                .vault_entries()
                .into_iter()
                .find(|e| e.id == auth.vault)
                .ok_or_else(|| ApiError::not_found("Unknown vault"))?
                .templates_folder();
            let rel = match rel.ends_with(".md") {
                true => rel.to_string(),
                false => format!("{rel}.md"),
            };
            let text = vault.template_file(&folder, &format!("{folder}/{rel}")).await?;
            let title = id.rsplit('/').next().unwrap_or(id);
            rendered = without_foam_template(render(&text, title, &Moment::now()));
            // `{{title}}` repeated can grow a template past what the index reads back.
            if rendered.len() as u64 > MAX_NOTE_BYTES {
                return Err(ApiError(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    format!(
                        "The rendered template is {} bytes, over the {MAX_NOTE_BYTES}-byte limit of a note",
                        rendered.len()
                    ),
                    Some("too-large"),
                ));
            }
            &rendered
        }
    };
    let save = Save {
        body,
        frontmatter,
        frontmatter_text: None,
        expected_hash: None,
        create_only: true,
    };
    let (_, raw) = vault
        .save_note(id, save, &auth.actor)
        .await
        .map_err(|e| match e {
            VaultError::Conflict(_) => ApiError(
                StatusCode::CONFLICT,
                "A note with that id already exists".into(),
                Some("exists"),
            ),
            e => e.into(),
        })?;
    state.emit_agent(auth, "created", Some(id));
    Ok(json!({ "id": id, "contentHash": content_hash(&raw) }))
}

/// Sets and removes frontmatter keys of the note whose file has the hash `expected`, in place
/// (`Vault::patch_frontmatter`: `400 frontmatter-style` when it cannot). Returns the new hash.
pub(crate) async fn patch_frontmatter(
    state: &AppState,
    auth: &AgentAuth,
    id: &str,
    set: &Map<String, Value>,
    unset: &[String],
    expected: &str,
) -> Result<String, ToolError> {
    require_write(auth)?;
    content_hash_arg(expected)?;
    if set.is_empty() && unset.is_empty() {
        return Err(ApiError::bad_request("Nothing to patch: give \"set\" or \"unset\"").into());
    }
    if unset.iter().any(|key| set.contains_key(key)) {
        return Err(ApiError::bad_request("A key cannot be both set and unset").into());
    }
    let raw = server::vault(state, &auth.vault)?
        .patch_frontmatter(id, set, unset, expected, &auth.actor)
        .await?;
    state.emit_agent(auth, "changed", Some(id));
    Ok(content_hash(&raw))
}

/// `{ notes: [{ id, title, contentHash, frontmatter: { <keys> } }], truncated }`: the notes under
/// `folder` whose frontmatter `key=value` holds (`Vault::query_notes`), by id, at most `limit`.
pub(crate) async fn query_notes(
    state: &AppState,
    auth: &AgentAuth,
    folder: &str,
    filter: Option<&str>,
    keys: &[String],
    limit: usize,
) -> Result<Value, ApiError> {
    let filter = match filter.map(str::trim).filter(|w| !w.is_empty()) {
        None => None,
        Some(filter) => {
            let (key, value) = filter
                .split_once('=')
                .filter(|(key, _)| !key.trim().is_empty())
                .ok_or_else(|| ApiError::bad_request("\"where\" must be key=value"))?;
            Some((key.trim().to_string(), value.trim().to_string()))
        }
    };
    let (rows, truncated) = server::vault(state, &auth.vault)?
        .query_notes(folder, filter, limit.clamp(1, MAX_QUERY), QUERY_BYTES)
        .await?;
    let notes: Vec<Value> = rows
        .into_iter()
        .map(|(note, hash)| {
            let picked: Map<String, Value> = keys
                .iter()
                .filter_map(|key| Some((key.clone(), note.frontmatter.get(key)?.clone())))
                .collect();
            json!({ "id": note.id, "title": note.title, "contentHash": hash, "frontmatter": picked })
        })
        .collect();
    Ok(json!({ "notes": notes, "truncated": truncated }))
}

/// Moves or renames note `id` to `to` through the UI's move (ADR-028: links rewritten, same
/// refusals). `{ id, links }`, `id` where it landed.
pub(crate) async fn move_note(
    state: &Shared,
    auth: &AgentAuth,
    id: &str,
    to: &str,
) -> Result<Value, ApiError> {
    require_write(auth)?;
    let vault = server::vault(state, &auth.vault)?;
    let (landed, links) = server::move_item(
        state,
        (&auth.vault, vault),
        (id.trim(), to.trim()),
        false,
        &auth.actor,
        true,
    )
    .await?;
    Ok(json!({ "id": landed, "links": links.answer() }))
}

/// The most versions one `list_versions` answers (`history::list`'s page).
pub(crate) const MAX_VERSIONS: usize = 100;

/// `{ versions: [{ id, at, author, via, size, hash, label }], next }` of note `id`, newest first
/// (`history::list`, ADR-036 § 10).
pub(crate) async fn list_versions(
    state: &AppState,
    auth: &AgentAuth,
    id: &str,
    before: Option<i64>,
    limit: Option<usize>,
) -> Result<Value, ApiError> {
    let vault = server::vault(state, &auth.vault)?;
    Ok(history::list(&vault, id.trim(), before, limit).await?)
}

/// Writes version `version` of note `id` back over the file of hash `expected`, as the app's
/// restore does (`history::restore`). `{ id, contentHash, version }`, the last being the new one.
pub(crate) async fn restore_version(
    state: &AppState,
    auth: &AgentAuth,
    id: &str,
    version: i64,
    expected: &str,
) -> Result<Value, ToolError> {
    require_write(auth)?;
    content_hash_arg(expected)?;
    let vault = server::vault(state, &auth.vault)?;
    let (id, new, text) =
        history::restore(&vault, version, Some(id.trim()), expected, &auth.actor).await?;
    state.emit_agent(auth, "changed", Some(&id));
    Ok(json!({ "id": id, "contentHash": content_hash(&text), "version": new }))
}

/// `[{ id, title }]` sorted by title; a note that is not indexed has none.
pub(crate) async fn list_backlinks(
    state: &AppState,
    auth: &AgentAuth,
    id: &str,
) -> Result<Value, ApiError> {
    match server::vault(state, &auth.vault)?.read_note(id).await {
        Ok(read) => Ok(json!(read
            .backlinks
            .iter()
            .map(|note| json!({ "id": note.id, "title": note.title }))
            .collect::<Vec<_>>())),
        Err(VaultError::NotFound(_)) => Ok(json!([])),
        Err(e) => Err(e.into()),
    }
}

pub(crate) async fn get_graph(state: &AppState, auth: &AgentAuth) -> Result<Value, ApiError> {
    Ok(json!(server::vault(state, &auth.vault)?.graph().await?))
}

/// Appends `- [ ] text` to `note` (default `inbox/tasks`, created with a `# Tasks` heading);
/// the note keeps its frontmatter. `{ noteId, content }` (the body written).
pub(crate) async fn create_task(
    state: &AppState,
    auth: &AgentAuth,
    text: &str,
    note: Option<&str>,
) -> Result<Value, ApiError> {
    require_write(auth)?;
    let text = text.trim();
    if text.is_empty() {
        return Err(ApiError::bad_request("Task text is required."));
    }
    let note = note
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(DEFAULT_TASK_NOTE);
    let (created, body) = server::vault(state, &auth.vault)?
        .append_task(note, &format!("- [ ] {text}"), &auth.actor)
        .await?;
    let change = if created { "created" } else { "changed" };
    state.emit_agent(auth, change, Some(note));
    Ok(json!({ "noteId": note, "content": body }))
}

// --- MCP server --------------------------------------------------------------------------------

fn tool(
    name: &'static str,
    description: &'static str,
    properties: Value,
    required: &[&str],
) -> Tool {
    let schema = json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    });
    let Value::Object(schema) = schema else {
        unreachable!("a JSON object")
    };
    Tool::new(name, description, Arc::new(schema))
}

/// The tool list of Node's `createFluffmindMcpServer` (its zod schemas as JSON Schema).
pub fn tools() -> Vec<Tool> {
    let id =
        |description: &str| json!({ "type": "string", "minLength": 1, "description": description });
    let hash = |description: &str| json!({ "type": "string", "pattern": "^[0-9a-fA-F]{64}$", "description": description });
    vec![
        tool(
            "get_workspace",
            "Return the workspace this MCP connection is bound to (id, name, slug, scope, mcpEnabled, contentRoots).",
            json!({}),
            &[],
        ),
        tool(
            "search_notes",
            "Search notes by title or id (case-insensitive).",
            json!({
                "query": id("Search string matched against note title and id"),
                "limit": { "type": "integer", "minimum": 1, "maximum": 100, "description": "Max results (default 20)" },
            }),
            &["query"],
        ),
        tool(
            "read_note",
            "Read a note markdown body and frontmatter by id, with the contentHash of its file.",
            json!({ "id": id("Note id, e.g. \"projets/index\"") }),
            &["id"],
        ),
        tool(
            "write_note",
            "Create or update a note (the whole markdown file, frontmatter included). With expected_content_hash, only over the file of that hash.",
            json!({
                "id": id("Note id, e.g. \"projets/my-note\""),
                "content": { "type": "string", "description": "Full markdown file content including optional frontmatter" },
                "expected_content_hash": hash("The contentHash read_note answered: a note changed or moved since is an error, nothing written"),
            }),
            &["id", "content"],
        ),
        tool(
            "create_note",
            "Create a note, never over an existing one: from content (and frontmatter), or from a vault template.",
            json!({
                "id": id("New note id, e.g. \"foam/board/my-card\""),
                "content": { "type": "string", "description": "Markdown: the body when frontmatter is given, else the whole file" },
                "frontmatter": { "type": "object", "description": "Frontmatter properties" },
                "template": { "type": "string", "description": "A template under the vault's templates folder, e.g. \"card.md\" (excludes content and frontmatter)" },
            }),
            &["id"],
        ),
        tool(
            "patch_frontmatter",
            "Set or remove frontmatter properties of a note in place; the body and the other properties keep their bytes.",
            json!({
                "id": id("Note id"),
                "set": { "type": "object", "description": "Properties to set" },
                "unset": { "type": "array", "items": { "type": "string" }, "description": "Properties to remove" },
                "expected_content_hash": hash("The contentHash read_note or query_notes answered"),
            }),
            &["id", "expected_content_hash"],
        ),
        tool(
            "query_notes",
            "List the notes under a folder whose frontmatter matches key=value (a list holding the value matches), with their contentHash.",
            json!({
                "folder": { "type": "string", "description": "Vault-relative folder, e.g. \"foam/board\" (default: the whole vault)" },
                "where": { "type": "string", "description": "key=value, e.g. \"status=ready\"" },
                "keys": { "type": "array", "items": { "type": "string" }, "description": "Frontmatter properties to answer" },
                "limit": { "type": "integer", "minimum": 1, "maximum": MAX_QUERY, "description": "Max results (default 1000)" },
            }),
            &[],
        ),
        tool(
            "move_note",
            "Move or rename a note; links to it are rewritten as the app's move does.",
            json!({ "id": id("Note id"), "to": id("New note id") }),
            &["id", "to"],
        ),
        tool(
            "list_versions",
            "List the stored versions of a note, newest first: { versions: [{ id, at, author, via, size, hash, label }], next }.",
            json!({
                "id": id("Note id"),
                "before": { "type": "integer", "description": "Only versions older than this version id (the last answer's next)" },
                "limit": { "type": "integer", "minimum": 1, "maximum": MAX_VERSIONS, "description": "Max results (default 100)" },
            }),
            &["id"],
        ),
        tool(
            "restore_version",
            "Write a version of a note back over the current file, as the app's Restore does.",
            json!({
                "id": id("Note id"),
                "version": { "type": "integer", "description": "A version id list_versions answered" },
                "expected_content_hash": hash("The contentHash read_note answered: a note changed since is an error, nothing written"),
            }),
            &["id", "version", "expected_content_hash"],
        ),
        tool(
            "list_backlinks",
            "List notes that link to the given note id via wikilinks.",
            json!({ "id": id("Target note id") }),
            &["id"],
        ),
        tool(
            "get_graph",
            "Return the vault wikilink graph (nodes and edges).",
            json!({}),
            &[],
        ),
        tool(
            "create_task",
            "Append an unchecked markdown task (- [ ]) to a note. Creates inbox/tasks when missing.",
            json!({
                "text": id("Task description"),
                "note_id": { "type": "string", "description": "Target note id (default: inbox/tasks)" },
            }),
            &["text"],
        ),
    ]
}

fn string<'a>(args: &'a JsonObject, key: &str) -> Result<Option<&'a str>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err(format!("Invalid arguments: \"{key}\" must be a string")),
    }
}

fn object<'a>(args: &'a JsonObject, key: &str) -> Result<Option<&'a JsonObject>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Object(map)) => Ok(Some(map)),
        Some(_) => Err(format!("Invalid arguments: \"{key}\" must be an object")),
    }
}

fn strings(args: &JsonObject, key: &str) -> Result<Vec<String>, String> {
    let wrong = || format!("Invalid arguments: \"{key}\" must be a list of strings");
    match args.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| item.as_str().map(str::to_string).ok_or_else(wrong))
            .collect(),
        Some(_) => Err(wrong()),
    }
}

/// A required string; `non_empty` as zod's `.min(1)`.
fn required<'a>(args: &'a JsonObject, key: &str, non_empty: bool) -> Result<&'a str, String> {
    string(args, key)?
        .filter(|s| !non_empty || !s.is_empty())
        .ok_or_else(|| format!("Invalid arguments: \"{key}\" is required"))
}

/// Pretty JSON, as Node answers, unless it is over `MAX_OUTPUT`.
fn answer(value: &Value) -> CallToolResult {
    let text = serde_json::to_string_pretty(value).unwrap_or_default();
    if text.len() > MAX_OUTPUT {
        return CallToolResult::error(vec![ContentBlock::text(format!(
            "The result is {} bytes, over the {MAX_OUTPUT}-byte limit of a tool answer: narrow the request (a smaller limit, another note).",
            text.len()
        ))]);
    }
    CallToolResult::success(vec![ContentBlock::text(text)])
}

/// Error texts echo what the agent sent (an id): cut at `MAX_ERROR` bytes.
fn tool_error(mut message: String) -> CallToolResult {
    if message.len() > MAX_ERROR {
        let mut end = MAX_ERROR;
        while !message.is_char_boundary(end) {
            end -= 1;
        }
        message.truncate(end);
        message.push('…');
    }
    CallToolResult::error(vec![ContentBlock::text(message)])
}

/// One `fluffmind` MCP server per request (HTTP) or per process (stdio).
#[derive(Clone)]
pub struct Mcp {
    state: Shared,
    /// stdio: the vault and scope of the whole process; HTTP: `None`, the gate's `AgentAuth`.
    fixed: Option<AgentAuth>,
}

impl Mcp {
    fn auth(&self, context: &RequestContext<RoleServer>) -> Option<AgentAuth> {
        self.fixed.clone().or_else(|| {
            context
                .extensions
                .get::<Parts>()
                .and_then(|parts| parts.extensions.get::<AgentAuth>())
                .cloned()
        })
    }

    /// Runs tool `name`; `Err` is the tool error text the agent sees.
    async fn run(&self, auth: &AgentAuth, name: &str, args: &JsonObject) -> Result<Value, String> {
        let state = &self.state;
        let message = |e: ApiError| e.1;
        match name {
            "get_workspace" => get_workspace(state, auth).map_err(message),
            "search_notes" => {
                let query = required(args, "query", true)?;
                let limit = match args.get("limit") {
                    None | Some(Value::Null) => 20,
                    Some(limit) => limit
                        .as_i64()
                        .filter(|l| (1..=100).contains(l))
                        .ok_or("Invalid arguments: \"limit\" must be an integer from 1 to 100")?,
                };
                search_notes(state, auth, query, limit)
                    .await
                    .map_err(message)
            }
            "read_note" => read_note(state, auth, required(args, "id", true)?)
                .await
                .map_err(message),
            "write_note" => {
                let id = required(args, "id", true)?;
                let content = required(args, "content", false)?;
                let expected = string(args, "expected_content_hash")?;
                let hash = write_note(state, auth, id, content, expected)
                    .await
                    .map_err(ToolError::text)?;
                Ok(json!({ "id": id, "committed": false, "pushed": false, "contentHash": hash }))
            }
            "create_note" => {
                let id = required(args, "id", true)?;
                let content = string(args, "content")?;
                let frontmatter = object(args, "frontmatter")?;
                let template = string(args, "template")?;
                create_note(state, auth, id, content, frontmatter, template)
                    .await
                    .map_err(message)
            }
            "patch_frontmatter" => {
                let id = required(args, "id", true)?;
                let set = object(args, "set")?.cloned().unwrap_or_default();
                let unset = strings(args, "unset")?;
                let expected = required(args, "expected_content_hash", true)?;
                let hash = patch_frontmatter(state, auth, id, &set, &unset, expected)
                    .await
                    .map_err(ToolError::text)?;
                Ok(json!({ "id": id, "contentHash": hash }))
            }
            "query_notes" => {
                let folder = string(args, "folder")?.unwrap_or("");
                let filter = string(args, "where")?;
                let keys = strings(args, "keys")?;
                let limit = match args.get("limit") {
                    None | Some(Value::Null) => MAX_QUERY,
                    Some(limit) => limit
                        .as_u64()
                        .filter(|l| (1..=MAX_QUERY as u64).contains(l))
                        .ok_or("Invalid arguments: \"limit\" must be an integer from 1 to 1000")?
                        as usize,
                };
                query_notes(state, auth, folder, filter, &keys, limit)
                    .await
                    .map_err(message)
            }
            "move_note" => {
                let id = required(args, "id", true)?;
                let to = required(args, "to", true)?;
                move_note(state, auth, id, to).await.map_err(message)
            }
            "list_versions" => {
                let id = required(args, "id", true)?;
                let before = match args.get("before") {
                    None | Some(Value::Null) => None,
                    Some(before) => Some(
                        before
                            .as_i64()
                            .ok_or("Invalid arguments: \"before\" must be an integer")?,
                    ),
                };
                let limit = match args.get("limit") {
                    None | Some(Value::Null) => None,
                    Some(limit) => Some(
                        limit
                            .as_u64()
                            .filter(|l| (1..=MAX_VERSIONS as u64).contains(l))
                            .ok_or(
                                "Invalid arguments: \"limit\" must be an integer from 1 to 100",
                            )? as usize,
                    ),
                };
                list_versions(state, auth, id, before, limit)
                    .await
                    .map_err(message)
            }
            "restore_version" => {
                let id = required(args, "id", true)?;
                let version = args
                    .get("version")
                    .and_then(Value::as_i64)
                    .ok_or("Invalid arguments: \"version\" must be an integer")?;
                let expected = required(args, "expected_content_hash", true)?;
                restore_version(state, auth, id, version, expected)
                    .await
                    .map_err(ToolError::text)
            }
            "list_backlinks" => list_backlinks(state, auth, required(args, "id", true)?)
                .await
                .map_err(message),
            "get_graph" => get_graph(state, auth).await.map_err(message),
            "create_task" => {
                let text = required(args, "text", true)?;
                let note = string(args, "note_id")?;
                create_task(state, auth, text, note).await.map_err(message)
            }
            _ => Err(format!("Unknown tool: {name}")),
        }
    }
}

impl ServerHandler for Mcp {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("fluffmind", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(tools()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        // The gate lets no agent request through without one.
        let auth = self
            .auth(&context)
            .ok_or_else(|| ErrorData::internal_error("No agent token on this request", None))?;
        if !tools().iter().any(|t| t.name == request.name) {
            return Err(ErrorData::invalid_params(
                format!("Unknown tool: {}", request.name),
                None,
            ));
        }
        let args = request.arguments.unwrap_or_default();
        let result = match self.run(&auth, &request.name, &args).await {
            Ok(value) => answer(&value),
            Err(message) => tool_error(message),
        };
        Ok(result.into())
    }
}

/// `/api/mcp`: stateless streamable HTTP with JSON answers. The gate already checked the
/// token and the `Host`; the body cap is the API's.
pub(crate) fn http_service(state: Shared) -> StreamableHttpService<Mcp, NeverSessionManager> {
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .disable_allowed_hosts()
        .with_max_request_body_bytes(BODY_LIMIT);
    StreamableHttpService::new(
        move || {
            Ok(Mcp {
                state: state.clone(),
                fixed: None,
            })
        },
        Arc::new(NeverSessionManager::default()),
        config,
    )
}

impl Mcp {
    /// A server bound to `vault` of `config` with `scope`, no token: `fluffmind mcp`.
    pub fn for_vault(config: Config, vault: &str, scope: Role) -> Result<Self, String> {
        let state = server::state(config)?;
        server::vault(&state, vault).map_err(|e| e.1)?;
        Ok(Self {
            state,
            fixed: Some(AgentAuth {
                vault: vault.to_string(),
                scope,
                token: None,
                actor: Actor {
                    author: Author::Owner,
                    via: Some(Via::Agent("stdio".into())),
                },
            }),
        })
    }

    /// Runs a tool as its bound vault and scope (`for_vault`): the stdio path without the
    /// transport. `Err` is the tool error text.
    pub async fn call(&self, name: &str, args: Value) -> Result<Value, String> {
        let auth = self.fixed.clone().ok_or("No bound vault")?;
        let Value::Object(args) = args else {
            return Err("Invalid arguments: an object is required".into());
        };
        self.run(&auth, name, &args).await
    }
}

/// `fluffmind mcp`: serves `vault` of `config` over stdin/stdout with the write scope, as
/// Node's stdio server (the local user owns the files anyway), until stdin closes.
pub async fn stdio(config: Config, vault: &str) -> Result<(), String> {
    let mcp = Mcp::for_vault(config, vault, Role::Write)?;
    let state = mcp.state.clone();
    let running = mcp
        .serve(rmcp::transport::stdio())
        .await
        .map_err(|e| format!("MCP stdio: {e}"))?;
    running
        .waiting()
        .await
        .map_err(|e| format!("MCP stdio: {e}"))?;
    // A session is often shorter than an author's pause.
    state.commit_pending().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_errors_are_bounded_too() {
        let text = |result: CallToolResult| result.content[0].as_text().unwrap().text.clone();
        assert_eq!(text(tool_error("short".into())), "short");
        // An id of megabytes echoed back is cut, on a char boundary.
        let long = text(tool_error(format!(
            "Note not found: {}",
            "é".repeat(MAX_OUTPUT)
        )));
        assert!(long.len() <= MAX_ERROR + '…'.len_utf8() && long.ends_with('…'));
    }
}
