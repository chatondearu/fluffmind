//! The agent CLI in the binary (ADR-034 § 2, 3, 8; PRD-052 § 2; card A3): `fluffmind note …`
//! reads and writes a vault of a named server through its agent API (`/api/agent/*`), and
//! `fluffmind agent login|status|logout` keeps that server's agent token. No Node, and it never
//! opens the data dir (`fluffmind.db`, deploy keys): only `<config dir>/fluffmind/credentials.toml`.
//! The one exception is `agent login --desktop`, typed by the user (card A4): it issues the
//! credential on this computer's instance as its Settings → Agents switch does.
//!
//! Target: `--server <origin> --vault <id>` with the token stored by `agent login` for exactly
//! that origin and vault, or `FLUFFMIND_URL` + `FLUFFMIND_TOKEN` (both, or neither; the env token
//! is never sent to a `--server`). Origins as ADR-025 § 6 (`remote::parse_origin`), one hardened
//! client (`remote::Client`: OS trust store, no redirect followed, no proxy).
//!
//! JSON on stdout (`--pretty`), errors as `{ error, reason? }` on stderr (a 409 adds the server's
//! `contentHash`). Exit codes: 0 ok, 1 business (404, 409, 400…), 2 config or auth, 3 network
//! (a redirect included), 4 queued (reserved for the outbox, card A7).

use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use axum::body::Bytes;
use clap::{ArgGroup, Args, Subcommand};
use reqwest::{Method, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::agent::{CliLink, AGENT_API, TOKEN_PREFIX};
use crate::config::is_valid_id;
use crate::remote::{parse_origin, Client, Failure, LIMITS};

/// `fluffmind serve`'s default address, for `agent login --desktop`.
const DESKTOP_ORIGIN: &str = "http://127.0.0.1:8788";
const OK: u8 = 0;
const BUSINESS: u8 = 1;
const CONFIG: u8 = 2;
const NETWORK: u8 = 3;

/// Where the target comes from: these flags, else `FLUFFMIND_URL` + `FLUFFMIND_TOKEN`.
#[derive(Args, Debug, Default)]
pub struct Target {
    /// Server origin (`https://…`, or `http://` to a loopback IP), with --vault; the token is the
    /// one `fluffmind agent login` stored for both
    #[arg(long, global = true, id = "target_server")]
    server: Option<String>,
    /// Vault id on that server, with --server
    // Its own id: the bare run's `--vault` (a folder, `ServeArgs`) is another argument.
    #[arg(long, global = true, id = "target_vault")]
    vault: Option<String>,
    /// Indent the JSON answer
    #[arg(long, global = true)]
    pretty: bool,
}

/// Read and write notes of a vault through a server's agent API (JSON on stdout; exit 0 ok,
/// 1 business, 2 config/auth, 3 network, 4 queued)
#[derive(Args, Debug)]
pub struct NoteArgs {
    #[command(subcommand)]
    command: NoteCommand,
    #[command(flatten)]
    target: Target,
}

#[derive(Subcommand, Debug)]
enum NoteCommand {
    /// A note: `{ id, title, frontmatter, content, contentHash }`
    Read { id: String },
    /// Replace a note's whole file, only over the hash read (`--expect`), or create it
    /// (`--create`, never over an existing note)
    Write(WriteArgs),
    /// A new note (never over an existing one), from text or from a template of the vault
    Create(CreateArgs),
    /// Set and remove frontmatter keys in place, over the hash read
    Patch(PatchArgs),
    /// Notes under a folder whose frontmatter matches `key=value`
    Query(QueryArgs),
    /// Notes whose id or title matches
    Search {
        query: String,
        #[arg(long)]
        limit: Option<u32>,
    },
    /// Move or rename a note; links to it are rewritten
    Move { id: String, to: String },
}

#[derive(Args, Debug)]
#[command(group(ArgGroup::new("input").required(true).args(["file", "stdin"])))]
#[command(group(ArgGroup::new("mode").required(true).args(["expect", "create"])))]
struct WriteArgs {
    id: String,
    /// Read the new text from this file
    #[arg(long)]
    file: Option<PathBuf>,
    /// Read the new text from stdin
    #[arg(long)]
    stdin: bool,
    /// The `contentHash` the note had when read: a 409 if it changed since
    #[arg(long)]
    expect: Option<String>,
    /// Create the note (a 409 if it exists)
    #[arg(long)]
    create: bool,
}

#[derive(Args, Debug)]
#[command(group(ArgGroup::new("input").required(true).args(["template", "file", "stdin"])))]
struct CreateArgs {
    id: String,
    /// A file of the vault's templates folder (`.md` optional), rendered as the app does
    #[arg(long)]
    template: Option<String>,
    #[arg(long)]
    file: Option<PathBuf>,
    #[arg(long)]
    stdin: bool,
}

#[derive(Args, Debug)]
#[command(group(ArgGroup::new("change").required(true).multiple(true).args(["set", "unset"])))]
struct PatchArgs {
    id: String,
    /// `key=value` (a string), repeatable
    #[arg(long, value_name = "KEY=VALUE")]
    set: Vec<String>,
    /// A key to remove, repeatable
    #[arg(long, value_name = "KEY")]
    unset: Vec<String>,
    /// The `contentHash` the note had when read
    #[arg(long)]
    expect: String,
}

#[derive(Args, Debug)]
struct QueryArgs {
    /// Vault folder (default: the whole vault)
    #[arg(long, default_value = "")]
    folder: String,
    /// `key=value`: a scalar equal to it, or a list holding it
    #[arg(long = "where", value_name = "KEY=VALUE")]
    filter: Option<String>,
    /// Frontmatter keys to answer, comma-separated
    #[arg(long)]
    keys: Option<String>,
    #[arg(long)]
    limit: Option<u32>,
}

/// Keep a server's agent token for the CLI (in the user's config dir, never in a repo)
#[derive(Args, Debug)]
pub struct AgentArgs {
    #[command(subcommand)]
    command: AgentCommand,
    #[command(flatten)]
    target: Target,
}

#[derive(Subcommand, Debug)]
enum AgentCommand {
    /// Store an agent token (`fm_agent_…`) for --server and --vault, read from a prompt or stdin
    /// (never the command line), once the server accepts it
    Login {
        /// Refused: a token on the command line leaks through `ps` and the shell history
        #[arg(hide = true)]
        token: Option<String>,
        /// This computer's Fluffmind (solo): turn agent access on for --vault and store a new
        /// `cli@<hostname>` token for it, as its switch in Settings → Agents does (opens the data
        /// dir; --server defaults to http://127.0.0.1:8788)
        #[arg(long)]
        desktop: bool,
        /// With --desktop: directory holding fluffmind.toml and fluffmind.db [default: ~/.fluffmind]
        #[arg(long, env = "FLUFFMIND_DATA_DIR")]
        data_dir: Option<PathBuf>,
    },
    /// The target's vault and scope as the server sees the token; with no target, the stored
    /// credentials (origins and vaults, never tokens)
    Status,
    /// Forget the token stored for --server and --vault (the server keeps it until revoked there)
    Logout,
}

/// Why a command stops: its exit code and the JSON for stderr.
#[derive(Debug, PartialEq)]
struct Exit(u8, Value);

impl Exit {
    fn config(message: impl Into<String>) -> Self {
        Self(CONFIG, json!({ "error": message.into() }))
    }

    fn network(message: impl Into<String>, reason: &str) -> Self {
        Self(
            NETWORK,
            json!({ "error": message.into(), "reason": reason }),
        )
    }
}

type Outcome = Result<Value, Exit>;

fn print(value: &Value, pretty: bool) {
    let text = match pretty {
        true => serde_json::to_string_pretty(value),
        false => serde_json::to_string(value),
    }
    .unwrap_or_default();
    // A reader that went away (a closed pipe) is no reason to panic.
    let _ = writeln!(std::io::stdout(), "{text}");
}

fn finish(outcome: Outcome, pretty: bool) -> ExitCode {
    match outcome {
        Ok(value) => {
            print(&value, pretty);
            ExitCode::from(OK)
        }
        Err(Exit(code, error)) => {
            let _ = writeln!(std::io::stderr(), "{error}");
            ExitCode::from(code)
        }
    }
}

/// `fluffmind note …` or `fluffmind agent …` (a subcommand comes first: the bare run's flags
/// conflict with subcommands).
pub fn is_agent_command(first: Option<&std::ffi::OsString>) -> bool {
    first.is_some_and(|arg| arg == "note" || arg == "agent")
}

/// A mistake in the arguments, not a request for help or the version (those print as usual).
pub fn is_usage_error(error: &clap::Error) -> bool {
    use clap::error::ErrorKind;
    !matches!(
        error.kind(),
        ErrorKind::DisplayHelp
            | ErrorKind::DisplayVersion
            | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    )
}

/// `{ error, reason: "usage" }` on stderr, exit 2: clap's message without its usage block.
pub fn usage_error(error: &clap::Error) -> ExitCode {
    let text = error.render().to_string();
    let message = text
        .split("\n\n")
        .next()
        .unwrap_or_default()
        .trim()
        .trim_start_matches("error: ");
    finish(
        Err(Exit(
            CONFIG,
            json!({ "error": format!("{message} (see --help)"), "reason": "usage" }),
        )),
        false,
    )
}

pub async fn note(args: NoteArgs) -> ExitCode {
    let pretty = args.target.pretty;
    finish(run_note(args).await, pretty)
}

pub async fn agent(args: AgentArgs) -> ExitCode {
    let pretty = args.target.pretty;
    finish(run_agent(args).await, pretty)
}

// --- Checks before any request ---------------------------------------------------------------

/// A vault-relative note id (or folder, template): never absolute, never `..` or another dot
/// segment, never a backslash or an empty segment (PRD-052 § Security, path guards). The
/// server checks again; this keeps a bad id from leaving the machine.
fn check_id<'a>(id: &'a str, what: &str) -> Result<&'a str, Exit> {
    let bad = id.is_empty()
        || id.starts_with('/')
        || id.contains(['\\', '\0'])
        || id.split('/').any(|s| s.is_empty() || s.starts_with('.'));
    match bad {
        true => Err(Exit::config(format!(
            "{what} {id:?} must be a vault-relative path: no leading /, no backslash, no `..` or other segment starting with a dot"
        ))),
        false => Ok(id),
    }
}

fn check_hash(hash: &str) -> Result<&str, Exit> {
    match hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        true => Ok(hash),
        false => Err(Exit::config(
            "--expect must be the note's contentHash (64 hex digits) from `fluffmind note read`",
        )),
    }
}

/// `key=value` pairs of `--set` (values are strings).
fn parse_set(pairs: &[String]) -> Result<Map<String, Value>, Exit> {
    pairs
        .iter()
        .map(|pair| match pair.split_once('=') {
            Some((key, value)) if !key.trim().is_empty() => {
                Ok((key.trim().to_string(), Value::String(value.to_string())))
            }
            _ => Err(Exit::config(format!("--set {pair:?} must be key=value"))),
        })
        .collect()
}

fn read_text(file: Option<&Path>, stdin: bool) -> Result<Option<String>, Exit> {
    if let Some(file) = file {
        return std::fs::read_to_string(file)
            .map(Some)
            .map_err(|e| Exit::config(format!("Cannot read {}: {e}", file.display())));
    }
    if !stdin {
        return Ok(None);
    }
    let mut text = String::new();
    std::io::stdin()
        .read_to_string(&mut text)
        .map_err(|e| Exit::config(format!("Cannot read stdin as UTF-8 text: {e}")))?;
    Ok(Some(text))
}

// --- Credentials -----------------------------------------------------------------------------

/// `<config dir>/fluffmind/credentials.toml`: `[[credential]]` tables of `origin`, `vault` and
/// `token`, in plain (like a device credential, ADR-025 § 4), 0600 in a 0700 folder.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Credentials {
    #[serde(default, rename = "credential")]
    entries: Vec<Credential>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Credential {
    origin: String,
    vault: String,
    token: String,
    /// The origin is this computer's agent service (card A5, ADR-034 § 9): no answer from it
    /// is an outage, not a permission state (card A6). Absent: `false`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    service: Option<bool>,
}

impl Credentials {
    fn find(&self, origin: &str, vault: &str) -> Option<&Credential> {
        self.entries
            .iter()
            .find(|c| c.origin == origin && c.vault == vault)
    }

    /// Replaces the pair's entry; one without `service` takes its origin's.
    fn put(&mut self, mut credential: Credential) {
        self.remove(&credential.origin, &credential.vault);
        if credential.service.is_none() {
            credential.service = self
                .entries
                .iter()
                .find(|c| c.origin == credential.origin)
                .and_then(|c| c.service);
        }
        self.entries.push(credential);
    }

    fn remove(&mut self, origin: &str, vault: &str) -> bool {
        let before = self.entries.len();
        self.entries
            .retain(|c| !(c.origin == origin && c.vault == vault));
        self.entries.len() != before
    }
}

/// `<config dir>/fluffmind/credentials.toml`, if there is a config dir.
pub fn credentials_file() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join("fluffmind").join("credentials.toml"))
}

fn credentials_path() -> Result<PathBuf, Exit> {
    credentials_file().ok_or_else(|| Exit::config("No config directory (HOME is not set)"))
}

fn exit_message(exit: Exit) -> String {
    exit.1["error"].as_str().unwrap_or_default().to_string()
}

/// Stores `token` for `origin` + `vault` in `path` (the desktop switch, `agent::CliLink`),
/// replacing that pair's entry; `service`: an agent service answers there.
pub(crate) fn put_credential(
    path: &Path,
    origin: &str,
    vault: &str,
    token: &str,
    service: bool,
) -> Result<(), String> {
    let mut credentials = load_credentials(path).map_err(exit_message)?;
    credentials.put(Credential {
        origin: origin.into(),
        vault: vault.into(),
        token: token.into(),
        service: Some(service),
    });
    save_credentials(path, &credentials).map_err(exit_message)
}

/// Sets `service` on every entry of `origin` (the agent service switch); no entry (or no file)
/// writes nothing.
pub(crate) fn mark_service(path: &Path, origin: &str, service: bool) -> Result<(), String> {
    let mut credentials = load_credentials(path).map_err(exit_message)?;
    let mut changed = false;
    for entry in credentials
        .entries
        .iter_mut()
        .filter(|c| c.origin == origin)
    {
        changed |= entry.service != Some(service);
        entry.service = Some(service);
    }
    if changed {
        save_credentials(path, &credentials).map_err(exit_message)?;
    }
    Ok(())
}

/// The token stored in `path` for `origin` + `vault`, if any.
pub(crate) fn find_credential(
    path: &Path,
    origin: &str,
    vault: &str,
) -> Result<Option<String>, String> {
    let credentials = load_credentials(path).map_err(exit_message)?;
    Ok(credentials.find(origin, vault).map(|c| c.token.clone()))
}

/// Removes the entry of `origin` + `vault` from `path`, other entries untouched. No entry (or
/// no file) writes nothing.
pub(crate) fn remove_credential(path: &Path, origin: &str, vault: &str) -> Result<(), String> {
    let mut credentials = load_credentials(path).map_err(exit_message)?;
    if credentials.remove(origin, vault) {
        save_credentials(path, &credentials).map_err(exit_message)?;
    }
    Ok(())
}

fn load_credentials(path: &Path) -> Result<Credentials, Exit> {
    match std::fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text)
            .map_err(|e| Exit::config(format!("{} does not parse: {e}", path.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Credentials::default()),
        Err(e) => Err(Exit::config(format!("Cannot read {}: {e}", path.display()))),
    }
}

fn save_credentials(path: &Path, credentials: &Credentials) -> Result<(), Exit> {
    let text = toml::to_string(credentials).map_err(|e| Exit::config(e.to_string()))?;
    crate::fsio::write_private(path, text.as_bytes())
        .map_err(|e| Exit::config(format!("Cannot write {}: {e}", path.display())))
}

// --- Target and calls ------------------------------------------------------------------------

/// A server and the token for it.
struct Server {
    client: Client,
    origin: String,
    token: String,
}

fn origin(input: &str) -> Result<String, Exit> {
    parse_origin(input).map_err(|e| Exit::config(format!("{input:?}: {e}")))
}

/// The flags' origin and vault, both or neither.
fn flag_target(target: &Target) -> Result<Option<(String, String)>, Exit> {
    match (&target.server, &target.vault) {
        (Some(server), Some(vault)) => {
            if !is_valid_id(vault) {
                return Err(Exit::config(format!("--vault {vault:?} is not a vault id")));
            }
            Ok(Some((origin(server)?, vault.clone())))
        }
        (None, None) => Ok(None),
        _ => Err(Exit::config("--server and --vault go together")),
    }
}

/// `FLUFFMIND_URL` + `FLUFFMIND_TOKEN`, both or neither (a token never goes to an address it was
/// not given with).
fn env_target(
    url: Option<String>,
    token: Option<String>,
) -> Result<Option<(String, String)>, Exit> {
    let set = |v: Option<String>| v.filter(|v| !v.trim().is_empty());
    match (set(url), set(token)) {
        (Some(url), Some(token)) => Ok(Some((origin(&url)?, token.trim().to_string()))),
        (None, None) => Ok(None),
        (Some(_), None) => Err(Exit::config("FLUFFMIND_URL is set without FLUFFMIND_TOKEN")),
        (None, Some(_)) => Err(Exit::config(
            "FLUFFMIND_TOKEN is set without FLUFFMIND_URL: it is only sent to the address given with it",
        )),
    }
}

fn process_env_target() -> Result<Option<(String, String)>, Exit> {
    env_target(
        std::env::var("FLUFFMIND_URL").ok(),
        std::env::var("FLUFFMIND_TOKEN").ok(),
    )
}

fn client(origin: &str) -> Result<Client, Exit> {
    Client::new(origin, LIMITS).map_err(Exit::config)
}

fn server(target: &Target) -> Result<Server, Exit> {
    let (origin, token) = match flag_target(target)? {
        Some((origin, vault)) => {
            let path = credentials_path()?;
            let token = load_credentials(&path)?
                .find(&origin, &vault)
                .map(|c| c.token.clone())
                .ok_or_else(|| {
                    Exit::config(format!(
                        "No agent token for vault {vault} on {origin}: run `fluffmind agent login --server {origin} --vault {vault}`"
                    ))
                })?;
            (origin, token)
        }
        None => process_env_target()?.ok_or_else(|| {
            Exit::config("No target: give --server <origin> --vault <id>, or set FLUFFMIND_URL and FLUFFMIND_TOKEN")
        })?,
    };
    Ok(Server {
        client: client(&origin)?,
        origin,
        token,
    })
}

/// `/api/agent/<segments…>`, each segment percent-encoded, with `query`.
fn agent_path(segments: &[&str], query: &[(&str, &str)]) -> String {
    let mut url = Url::parse("http://x/api/agent").expect("a constant URL");
    if let Ok(mut path) = url.path_segments_mut() {
        path.extend(segments);
    }
    if !query.is_empty() {
        url.query_pairs_mut().extend_pairs(query);
    }
    match url.query() {
        Some(q) => format!("{}?{q}", url.path()),
        None => url.path().to_string(),
    }
}

fn network(failure: Failure, origin: &str) -> Exit {
    match failure {
        Failure::Offline => Exit::network(format!("{origin} does not answer"), "offline"),
        Failure::Timeout => Exit::network(format!("{origin} answered too slowly"), "timeout"),
        Failure::TooLarge => Exit::network(format!("{origin} answered too much"), "too-large"),
        Failure::Redirect(to) => Exit::network(
            format!("{origin} answers with a redirect (to {to}), never followed: give the server's own address"),
            "redirect",
        ),
    }
}

/// The exit code of an HTTP status: 401/403 config or auth, a 429 (the rate limit: retry later)
/// network, another 4xx business, else network.
fn exit_code(status: u16) -> u8 {
    match status {
        200..=299 => OK,
        401 | 403 => CONFIG,
        429 => NETWORK,
        400..=499 => BUSINESS,
        _ => NETWORK,
    }
}

/// The server must be FluffMind with agent API `AGENT_API` or later (`/health`, no token).
async fn check_server(client: &Client, origin: &str) -> Result<(), Exit> {
    let answer = client
        .call(Method::GET, "/health", None, None, LIMITS.call)
        .await
        .map_err(|f| network(f, origin))?;
    let health = answer.json();
    if answer.status() != 200 || health["app"] != "fluffmind" {
        return Err(Exit::config(format!("{origin} is not a FluffMind server")));
    }
    if health["agentApi"].as_u64().unwrap_or(0) < AGENT_API {
        return Err(Exit(
            CONFIG,
            json!({
                "error": format!("{origin} runs an older FluffMind (agent API {} or later needed): upgrade the server", AGENT_API),
                "reason": "upgrade-server",
            }),
        ));
    }
    Ok(())
}

impl Server {
    async fn call(&self, method: Method, path: &str, body: Option<Value>) -> Outcome {
        check_server(&self.client, &self.origin).await?;
        let body = body.map(|b| Bytes::from(serde_json::to_vec(&b).unwrap_or_default()));
        let answer = self
            .client
            .call(method, path, Some(&self.token), body, LIMITS.call)
            .await
            .map_err(|f| network(f, &self.origin))?;
        let (status, value) = (answer.status(), answer.json());
        match exit_code(status) {
            OK => Ok(value),
            code => Err(Exit(
                code,
                match value {
                    Value::Object(map) if map.get("error").is_some_and(Value::is_string) => {
                        Value::Object(map)
                    }
                    _ => json!({ "error": format!("{} answered HTTP {status}", self.origin) }),
                },
            )),
        }
    }
}

// --- Commands --------------------------------------------------------------------------------

async fn run_note(args: NoteArgs) -> Outcome {
    // Every check that needs no server first: a refused command sends nothing.
    let (method, path, body) = match &args.command {
        NoteCommand::Read { id } => {
            let id = check_id(id, "Note id")?;
            (Method::GET, note_path(id, None), None)
        }
        NoteCommand::Write(write) => {
            let id = check_id(&write.id, "Note id")?;
            let content = read_text(write.file.as_deref(), write.stdin)?.unwrap_or_default();
            match &write.expect {
                Some(hash) => {
                    let hash = check_hash(hash)?;
                    let body = json!({ "content": content, "expectedContentHash": hash });
                    (Method::PUT, note_path(id, None), Some(body))
                }
                None => {
                    let body = json!({ "id": id, "content": content });
                    (Method::POST, agent_path(&["notes"], &[]), Some(body))
                }
            }
        }
        NoteCommand::Create(create) => {
            let id = check_id(&create.id, "Note id")?;
            let mut body = json!({ "id": id });
            if let Some(template) = &create.template {
                body["template"] = json!(check_id(template, "Template")?);
            }
            if let Some(content) = read_text(create.file.as_deref(), create.stdin)? {
                body["content"] = json!(content);
            }
            (Method::POST, agent_path(&["notes"], &[]), Some(body))
        }
        NoteCommand::Patch(patch) => {
            let id = check_id(&patch.id, "Note id")?;
            let body = json!({
                "set": parse_set(&patch.set)?,
                "unset": patch.unset,
                "expectedContentHash": check_hash(&patch.expect)?,
            });
            (
                Method::PATCH,
                note_path(id, Some("frontmatter")),
                Some(body),
            )
        }
        NoteCommand::Query(query) => {
            let folder = query.folder.trim_end_matches('/');
            if !folder.is_empty() {
                check_id(folder, "Folder")?;
            }
            let limit = query.limit.map(|l| l.to_string());
            let mut pairs = vec![("folder", folder)];
            pairs.extend(query.filter.as_deref().map(|w| ("where", w)));
            pairs.extend(query.keys.as_deref().map(|k| ("keys", k)));
            pairs.extend(limit.as_deref().map(|l| ("limit", l)));
            (Method::GET, agent_path(&["notes"], &pairs), None)
        }
        NoteCommand::Search { query, limit } => {
            let limit = limit.map(|l| l.to_string());
            let mut pairs = vec![("q", query.as_str())];
            pairs.extend(limit.as_deref().map(|l| ("limit", l)));
            (Method::GET, agent_path(&["notes", "search"], &pairs), None)
        }
        NoteCommand::Move { id, to } => {
            let id = check_id(id, "Note id")?;
            let to = check_id(to, "Target id")?;
            (
                Method::POST,
                note_path(id, Some("move")),
                Some(json!({ "to": to })),
            )
        }
    };
    server(&args.target)?.call(method, &path, body).await
}

/// `/api/agent/notes/<id>[/<action>]`.
fn note_path(id: &str, action: Option<&str>) -> String {
    let mut segments = vec!["notes"];
    segments.extend(id.split('/'));
    segments.extend(action);
    agent_path(&segments, &[])
}

/// Never from argv (`ps`): a prompt without echo on a terminal, else one stdin line.
fn read_token() -> Result<String, Exit> {
    let stdin = std::io::stdin();
    let token = if stdin.is_terminal() {
        rpassword::prompt_password("Agent token (fm_agent_…): ")
            .map_err(|e| Exit::config(e.to_string()))?
    } else {
        let mut line = String::new();
        stdin
            .read_line(&mut line)
            .map_err(|e| Exit::config(e.to_string()))?;
        line
    };
    let token = token.trim().to_string();
    match token.starts_with(TOKEN_PREFIX) {
        true => Ok(token),
        false => Err(Exit::config(
            "Not an agent token (fm_agent_…): a vault owner creates one in Settings → Agents or with `fluffmind token create`",
        )),
    }
}

async fn run_agent(args: AgentArgs) -> Outcome {
    match args.command {
        AgentCommand::Login { token: Some(_), .. } => Err(Exit::config(
            "The token is never read from the command line: run `fluffmind agent login --server <origin> --vault <id>` and type or pipe it",
        )),
        AgentCommand::Login {
            desktop: true,
            data_dir,
            ..
        } => {
            let vault = args
                .target
                .vault
                .clone()
                .filter(|v| is_valid_id(v))
                .ok_or_else(|| Exit::config("agent login --desktop needs --vault <id>"))?;
            let origin = origin(args.target.server.as_deref().unwrap_or(DESKTOP_ORIGIN))?;
            // `parse_origin` allows http:// only to a loopback IP.
            if !origin.starts_with("http://") {
                return Err(Exit::config(
                    "--desktop is this computer's Fluffmind: --server must be http:// to a loopback IP",
                ));
            }
            let data_dir = data_dir
                .or_else(|| dirs::home_dir().map(|home| home.join(".fluffmind")))
                .ok_or_else(|| Exit::config("Set --data-dir or FLUFFMIND_DATA_DIR"))?;
            let link = CliLink {
                origin: origin.clone(),
                credentials: credentials_path()?,
                name: CliLink::token_name().await,
            };
            crate::agent::link_desktop(&data_dir, &vault, &link).map_err(Exit::config)?;
            Ok(json!({
                "origin": origin,
                "vault": vault,
                "scope": "write",
                "stored": link.credentials.display().to_string(),
            }))
        }
        AgentCommand::Login { token: None, .. } => {
            let (origin, vault) = flag_target(&args.target)?
                .ok_or_else(|| Exit::config("agent login needs --server <origin> and --vault <id>"))?;
            let path = credentials_path()?;
            let mut credentials = load_credentials(&path)?;
            let token = read_token()?;
            let server = Server {
                client: client(&origin)?,
                origin: origin.clone(),
                token,
            };
            let workspace = server
                .call(Method::GET, &agent_path(&["workspace"], &[]), None)
                .await?;
            if workspace["id"] != vault.as_str() {
                return Err(Exit::config(format!(
                    "This token is for vault {} on {origin}, not {vault}",
                    workspace["id"]
                )));
            }
            credentials.put(Credential {
                origin: origin.clone(),
                vault: vault.clone(),
                token: server.token,
                service: None,
            });
            save_credentials(&path, &credentials)?;
            Ok(json!({
                "origin": origin,
                "vault": vault,
                "scope": workspace["scope"],
                "stored": path.display().to_string(),
            }))
        }
        AgentCommand::Status => {
            // A blank variable counts as unset, as for every other command (`env_target`).
            if flag_target(&args.target)?.is_none() && process_env_target()?.is_none() {
                let path = credentials_path()?;
                let stored: Vec<Value> = load_credentials(&path)?
                    .entries
                    .iter()
                    .map(|c| json!({ "origin": c.origin, "vault": c.vault }))
                    .collect();
                return Ok(json!({ "credentials": stored, "file": path.display().to_string() }));
            }
            let server = server(&args.target)?;
            let mut workspace = server
                .call(Method::GET, &agent_path(&["workspace"], &[]), None)
                .await?;
            workspace["origin"] = json!(server.origin);
            Ok(workspace)
        }
        AgentCommand::Logout => {
            let (origin, vault) = flag_target(&args.target)?
                .ok_or_else(|| Exit::config("agent logout needs --server <origin> and --vault <id>"))?;
            let path = credentials_path()?;
            let mut credentials = load_credentials(&path)?;
            let removed = credentials.remove(&origin, &vault);
            if removed {
                save_credentials(&path, &credentials)?;
            }
            Ok(json!({ "origin": origin, "vault": vault, "removed": removed }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_stay_inside_the_vault() {
        for id in ["a", "foam/board/x", "notes/hello world", "a.b/c.md"] {
            assert!(check_id(id, "id").is_ok(), "{id}");
        }
        for id in [
            "",
            "/etc/passwd",
            "../x",
            "a/../b",
            "a/./b",
            "a/.hidden",
            ".git/config",
            "a\\b",
            "a//b",
            "a/",
            "..",
        ] {
            assert_eq!(check_id(id, "id").map_err(|e| e.0), Err(CONFIG), "{id}");
        }
    }

    #[test]
    fn set_pairs_and_hashes_are_checked() {
        let set = parse_set(&["status=ready".into(), "title=a=b".into(), "empty=".into()]).unwrap();
        assert_eq!(
            Value::Object(set),
            json!({ "status": "ready", "title": "a=b", "empty": "" })
        );
        assert!(parse_set(&["novalue".into()]).is_err());
        assert!(parse_set(&["=x".into()]).is_err());
        assert!(check_hash(&"a".repeat(64)).is_ok());
        assert!(check_hash("abc").is_err());
        assert!(check_hash(&"g".repeat(64)).is_err());
    }

    #[test]
    fn statuses_map_to_exit_codes() {
        assert_eq!(
            [200, 401, 403, 404, 409, 400, 422, 429, 500, 502].map(exit_code),
            [
                OK, CONFIG, CONFIG, BUSINESS, BUSINESS, BUSINESS, BUSINESS, NETWORK, NETWORK,
                NETWORK
            ]
        );
    }

    #[test]
    fn paths_encode_each_segment() {
        assert_eq!(
            note_path("notes/hello world", None),
            "/api/agent/notes/notes/hello%20world"
        );
        assert_eq!(
            note_path("a?b#c%", Some("move")),
            "/api/agent/notes/a%3Fb%23c%25/move"
        );
        assert_eq!(
            agent_path(
                &["notes"],
                &[("folder", "foam/board"), ("where", "status=ready")]
            ),
            "/api/agent/notes?folder=foam%2Fboard&where=status%3Dready"
        );
    }

    #[test]
    fn env_target_needs_both_and_a_valid_origin() {
        let some = |s: &str| Some(s.to_string());
        assert_eq!(env_target(None, None), Ok(None));
        assert_eq!(
            env_target(None, some("fm_agent_x")).map_err(|e| e.0),
            Err(CONFIG)
        );
        assert_eq!(
            env_target(some("https://a.example"), None).map_err(|e| e.0),
            Err(CONFIG)
        );
        assert_eq!(
            env_target(some("http://example.com"), some("t")).map_err(|e| e.0),
            Err(CONFIG),
            "http only to a loopback IP"
        );
        assert_eq!(
            env_target(some("https://A.example/"), some(" t ")),
            Ok(Some(("https://a.example".into(), "t".into())))
        );
    }

    #[test]
    fn credentials_are_keyed_by_origin_and_vault() {
        let credential = |origin: &str, vault: &str, token: &str| Credential {
            origin: origin.into(),
            vault: vault.into(),
            token: token.into(),
            service: None,
        };
        let mut credentials = Credentials::default();
        credentials.put(credential("https://a.example", "v", "t1"));
        credentials.put(credential("https://b.example", "v", "t2"));
        credentials.put(credential("https://a.example", "v", "t3"));
        assert_eq!(credentials.entries.len(), 2);
        assert_eq!(
            credentials.find("https://a.example", "v").unwrap().token,
            "t3"
        );
        assert!(credentials.find("https://a.example", "w").is_none());
        assert!(credentials.find("https://c.example", "v").is_none());
        let text = toml::to_string(&credentials).unwrap();
        let back: Credentials = toml::from_str(&text).unwrap();
        assert_eq!(back.entries, credentials.entries);
        assert!(credentials.remove("https://b.example", "v"));
        assert!(!credentials.remove("https://b.example", "v"));
        assert!(!text.contains("service"), "absent until a switch sets it");
    }

    /// Card A5: the agent service switch marks its origin's entries; a new entry of that origin
    /// (`agent login` by hand) takes the mark, others keep theirs.
    #[test]
    fn the_service_mark_follows_the_origin() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("credentials.toml");
        let local = "http://127.0.0.1:8788";
        put_credential(&path, local, "a", "t1", false).unwrap();
        put_credential(&path, "https://x.example", "a", "t2", false).unwrap();
        mark_service(&path, local, true).unwrap();
        let mut credentials = load_credentials(&path).unwrap();
        credentials.put(Credential {
            origin: local.into(),
            vault: "b".into(),
            token: "t3".into(),
            service: None,
        });
        let marks: Vec<_> = credentials
            .entries
            .iter()
            .map(|c| (c.origin.as_str(), c.vault.as_str(), c.service))
            .collect();
        assert_eq!(
            marks,
            [
                (local, "a", Some(true)),
                ("https://x.example", "a", Some(false)),
                (local, "b", Some(true)),
            ]
        );
        // No file: nothing written.
        let none = dir.path().join("none.toml");
        mark_service(&none, local, true).unwrap();
        assert!(!none.exists());
    }
}
