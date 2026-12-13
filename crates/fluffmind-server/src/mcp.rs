//! MCP (PLAN-043 R6): the 7 tools of the Node server (`apps/web/server/mcp/server.ts`), same
//! names and input schemas, over streamable HTTP at `/api/mcp` (an agent token, `agent.rs`;
//! stateless, as Node) and over stdio (`fluffmind mcp --vault …`, write scope, no token).
//!
//! The tool functions here also serve the agent REST API (`agent.rs`). Every one goes
//! through the vault (`vault.rs`): its path guards (no `..`, no absolute path, no symlink out
//! of the root), content roots and size caps, and the parser, which never runs frontmatter
//! (`---js` is not evaluated) and caps its depth and size. Writes need a `write` scope; tool
//! outputs are capped at `MAX_OUTPUT`.

use std::sync::Arc;

use axum::http::request::Parts;
use axum::http::StatusCode;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    JsonObject, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::{StreamableHttpServerConfig, StreamableHttpService};
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde_json::{json, Value};

use crate::agent::AgentAuth;
use crate::server::{self, ApiError, AppState, Config, Shared, BODY_LIMIT};
use crate::team::Role;
use crate::vault::{Save, VaultError};

/// The largest tool answer (pretty JSON text): a bigger graph or note is an error to narrow.
pub const MAX_OUTPUT: usize = 1024 * 1024;
const MAX_ERROR: usize = 4096;
const DEFAULT_TASK_NOTE: &str = "inbox/tasks";
const READ_ONLY: &str =
    "This agent token is read-only: create a write-scoped token to modify notes.";
const INSTRUCTIONS: &str = "Fluffmind vault MCP server. Notes are markdown files in a vault.
Use search_notes to find notes, read_note for full content, write_note to persist changes.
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

/// `{ id, title, frontmatter, content }` (content without the frontmatter).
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
        })),
        Err(VaultError::NotFound(_)) => Err(ApiError::not_found(&format!(
            "Note not found: {}",
            id.trim()
        ))),
        Err(e) => Err(e.into()),
    }
}

/// The whole file, frontmatter included, as the UI saves it (no Git on the save path).
pub(crate) async fn write_note(
    state: &AppState,
    auth: &AgentAuth,
    id: &str,
    content: &str,
) -> Result<(), ApiError> {
    require_write(auth)?;
    let created = server::vault(state, &auth.vault)?
        .write_note(id, content)
        .await?;
    let change = if created { "created" } else { "changed" };
    state.emit(&auth.vault, change, Some(id));
    Ok(())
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
    let vault = server::vault(state, &auth.vault)?;
    let line = format!("- [ ] {text}");
    // shortcut: read then save under two vault locks: a save of the same note in between is
    // overwritten (as on Node); one lock across both if people and agents share a task note.
    let body = match vault.read_note(note).await {
        Ok(read) => format!("{}\n{line}\n", read.note.content.trim_end()),
        Err(VaultError::NotFound(_)) => format!("# Tasks\n\n{line}\n"),
        Err(e) => return Err(e.into()),
    };
    let save = Save {
        body: &body,
        frontmatter: None,
        frontmatter_text: None,
        expected_hash: None,
        create_only: false,
    };
    let (created, _) = vault.save_note(note, save).await?;
    let change = if created { "created" } else { "changed" };
    state.emit(&auth.vault, change, Some(note));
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
            "Read a note markdown body and frontmatter by id.",
            json!({ "id": id("Note id, e.g. \"projets/index\"") }),
            &["id"],
        ),
        tool(
            "write_note",
            "Create or update a note (the whole markdown file, frontmatter included).",
            json!({
                "id": id("Note id, e.g. \"projets/my-note\""),
                "content": { "type": "string", "description": "Full markdown file content including optional frontmatter" },
            }),
            &["id", "content"],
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
                write_note(state, auth, id, content)
                    .await
                    .map_err(message)?;
                Ok(json!({ "id": id, "committed": false, "pushed": false }))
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
    let running = Mcp::for_vault(config, vault, Role::Write)?
        .serve(rmcp::transport::stdio())
        .await
        .map_err(|e| format!("MCP stdio: {e}"))?;
    running
        .waiting()
        .await
        .map_err(|e| format!("MCP stdio: {e}"))?;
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
