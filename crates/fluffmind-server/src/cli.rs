//! The agent CLI in the binary (ADR-034 § 2, 3, 8; PRD-052 § 2; card A3): `fluffmind note …`
//! reads and writes a vault of a named server through its agent API (`/api/agent/*`), and
//! `fluffmind agent login|status|logout` keeps that server's agent token. No Node, and it never
//! opens the data dir (`fluffmind.db`, deploy keys): only `<config dir>/fluffmind/credentials.toml`.
//! The one exception is `agent login --desktop`, typed by the user (card A4): it issues the
//! credential on this computer's instance as its Settings → Agents switch does.
//!
//! Target (D1, card A6, `resolve`): `--server <origin>` with `--vault <id>` (or the repo's
//! `.fluffmind.toml` vault) and the token stored by `agent login` for exactly that origin and
//! vault; else `FLUFFMIND_URL` + `FLUFFMIND_TOKEN` (both, or neither; the env token is never sent
//! to a `--server` or a mapping file's `server`); else a token stored for the vault: the mapping
//! file's `server` (that origin only), else a server's, else this computer's agent service (an
//! entry Settings → Agents wrote). Origins as ADR-025 § 6 (`remote::parse_origin`), one hardened
//! client (`remote::Client`: OS trust store, no redirect followed, no proxy).
//!
//! JSON on stdout (`--pretty`), errors as `{ error, reason? }` on stderr (a 409 adds the server's
//! `contentHash`). Exit codes: 0 ok, 1 business (404, 409, 400…), 2 config or auth, and a
//! permission state named with where to fix it (PRD-052 P2: `no-credential`, `service-off`,
//! `agent-off`; never retried, never queued), 3 network (a redirect included), 4 queued: a
//! change the target did not take through an outage waits in the outbox (`outbox.rs`, card A7).

mod outbox;

use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use axum::body::Bytes;
use clap::{ArgGroup, Args, Subcommand};
use reqwest::{Method, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::agent::{CliLink, AGENT_API, AGENT_OFF, TOKEN_PREFIX};
use crate::auth::DEVICE_PREFIX;
use crate::config::is_vault_ref;
use crate::remote::{parse_origin, Client, Failure, LIMITS};
pub use outbox::{outbox, OutboxArgs};
use outbox::{Change, Op, Outbox, Which};

/// `fluffmind serve`'s default address, for `agent login --desktop`.
const DESKTOP_ORIGIN: &str = "http://127.0.0.1:8788";
const OK: u8 = 0;
const BUSINESS: u8 = 1;
const CONFIG: u8 = 2;
const NETWORK: u8 = 3;
const QUEUED: u8 = 4;
/// The repo's mapping file (PRD-052 § 2), committed at its root, never a secret.
const MAPPING_FILE: &str = ".fluffmind.toml";

/// Where the target comes from: these flags, else `FLUFFMIND_URL` + `FLUFFMIND_TOKEN`, else a
/// token stored for the vault (`resolve`).
#[derive(Args, Debug, Default)]
pub struct Target {
    /// Server origin (`https://…`, or `http://` to a loopback IP), with --vault; the token is the
    /// one `fluffmind agent login` stored for both
    #[arg(long, global = true, id = "target_server")]
    server: Option<String>,
    /// Vault id (default: the `vault` of the repo's .fluffmind.toml); alone, the token stored for
    /// it picks the server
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
    /// The stored versions of a note, newest first: `{ versions, next }`
    History {
        id: String,
        /// Only versions older than this version id (the last answer's `next`)
        #[arg(long)]
        before: Option<i64>,
        #[arg(long)]
        limit: Option<u32>,
    },
    /// Write a version of a note back, only over the hash read
    Restore {
        id: String,
        /// A version id of `note history`
        version: i64,
        /// The `contentHash` the note has now, as read: a 409 if it changed since
        #[arg(long)]
        expect: String,
    },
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

/// `fluffmind note …`, `agent …` or `outbox …` (a subcommand comes first: the bare run's flags
/// conflict with subcommands).
pub fn is_agent_command(first: Option<&std::ffi::OsString>) -> bool {
    first.is_some_and(|arg| arg == "note" || arg == "agent" || arg == "outbox")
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
    /// The vault, when the target names it (not `FLUFFMIND_TOKEN`'s), for messages.
    vault: Option<String>,
    /// The credential's `service` mark (card A5): `Some(false)` is an agent service turned off.
    service: Option<bool>,
}

/// Where a command goes: an origin, the token for it and what its credential says.
#[derive(Debug, PartialEq)]
struct Route {
    origin: String,
    token: String,
    vault: Option<String>,
    service: Option<bool>,
}

impl From<&Credential> for Route {
    fn from(c: &Credential) -> Self {
        Self {
            origin: c.origin.clone(),
            token: c.token.clone(),
            vault: Some(c.vault.clone()),
            service: c.service,
        }
    }
}

/// A permission state (PRD-052 P2): exit 2 at once, never retried or queued, `error` naming
/// where to fix it.
fn permission(message: String, reason: &str) -> Exit {
    Exit(CONFIG, json!({ "error": message, "reason": reason }))
}

/// `{ warning }` on stderr; the command goes on.
fn warn(message: &str) {
    let _ = writeln!(std::io::stderr(), "{}", json!({ "warning": message }));
}

// --- Repo mapping file -----------------------------------------------------------------------

/// `.fluffmind.toml` (PRD-052 § 2): which vault holds this repo's project docs, under which
/// folder, and maybe on which server.
#[derive(Debug, Default, PartialEq)]
struct Mapping {
    /// The file, for messages.
    file: PathBuf,
    vault: Option<String>,
    /// The vault folder of the docs, no trailing `/` (`""`: the vault root). The vault holds it
    /// at the same path as the repo.
    folder: String,
    /// A hint: used only with a token stored for exactly this origin.
    server: Option<String>,
}

/// A mapping file is a few lines; more is not one.
const MAPPING_MAX: u64 = 64 * 1024;

/// The first `.fluffmind.toml` from `dir` up to its repository's root (the first folder holding
/// `.git`). Only inside a repository, and never from above `home`: a file planted in `/tmp` or a
/// parent folder picks nothing.
fn find_mapping(dir: &Path, home: Option<&Path>) -> Result<Option<Mapping>, Exit> {
    let mut found = None;
    for dir in dir.ancestors() {
        if home.is_some_and(|home| home != dir && home.starts_with(dir)) {
            break;
        }
        let file = dir.join(MAPPING_FILE);
        if found.is_none() && std::fs::symlink_metadata(&file).is_ok() {
            found = Some(file);
        }
        if dir.join(".git").exists() {
            return found.map(read_mapping).transpose();
        }
    }
    Ok(None)
}

/// The mapping file of the working directory's repository, if any.
fn mapping_here() -> Result<Option<Mapping>, Exit> {
    match std::env::current_dir() {
        Ok(dir) => find_mapping(&dir, dirs::home_dir().as_deref()),
        Err(_) => Ok(None),
    }
}

/// A regular file (never a symlink: it could name any file of the user's) of at most
/// `MAPPING_MAX` bytes.
fn read_mapping(file: PathBuf) -> Result<Mapping, Exit> {
    let refuse = |why: &str| Exit::config(format!("{}: {why}", file.display()));
    let meta = std::fs::symlink_metadata(&file).map_err(|e| refuse(&e.to_string()))?;
    if !meta.is_file() {
        return Err(refuse("must be a regular file, not a symlink"));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(&file)
        .and_then(|f| f.take(MAPPING_MAX + 1).read_to_end(&mut bytes))
        .map_err(|e| refuse(&e.to_string()))?;
    if bytes.len() as u64 > MAPPING_MAX {
        return Err(refuse("is over 64 KiB"));
    }
    let text = String::from_utf8(bytes).map_err(|_| refuse("is not UTF-8 text"))?;
    parse_mapping(&text, file)
}

fn parse_mapping(text: &str, file: PathBuf) -> Result<Mapping, Exit> {
    let name = file.display().to_string();
    let refuse = |why: &str| Exit::config(format!("{name}: {why}"));
    let no_token = "a token is never committed: remove it (and revoke it); `fluffmind agent login` stores one outside the repo";
    // The raw text: a token in a comment is committed all the same.
    if text.contains(TOKEN_PREFIX) || text.contains(DEVICE_PREFIX) {
        return Err(refuse(&format!(
            "holds a token (fm_agent_… or fm_device_…), {no_token}"
        )));
    }
    // The line only, never the parser's excerpt of the file's text.
    let table: toml::Table = text.parse().map_err(|e: toml::de::Error| {
        let line = e
            .span()
            .and_then(|span| text.get(..span.start))
            .map_or(String::new(), |before| {
                format!(" (line {})", before.matches('\n').count() + 1)
            });
        refuse(&format!("is not valid TOML{line}"))
    })?;
    let mut mapping = Mapping {
        file,
        ..Default::default()
    };
    for (key, value) in &table {
        match (key.as_str(), value.as_str()) {
            ("token", _) => return Err(refuse(&format!("has a `token` key, {no_token}"))),
            ("vault", Some(vault)) if is_vault_ref(vault) => mapping.vault = Some(vault.into()),
            ("vault", _) => return Err(refuse("`vault` must be a vault id")),
            ("folder", Some(folder)) => {
                let folder = folder.trim_end_matches('/');
                if !folder.is_empty() {
                    check_id(folder, "`folder`").map_err(|e| refuse(&exit_message(e)))?;
                }
                mapping.folder = folder.into();
            }
            ("server", Some(server)) => {
                mapping.server = Some(origin(server).map_err(|e| refuse(&exit_message(e)))?)
            }
            ("folder" | "server", _) => return Err(refuse(&format!("`{key}` must be a string"))),
            _ => warn(&format!("{name}: unknown key `{key}`, ignored")),
        }
    }
    Ok(mapping)
}

/// A repo path (`foam/board/x.md`, from the repo root) as its note id (`foam/board/x`), when
/// under the mapped folder; any other id as given.
fn note_id<'a>(mapping: Option<&Mapping>, id: &'a str) -> Result<&'a str, Exit> {
    let (Some(mapping), Some(stem)) = (mapping, id.strip_suffix(".md")) else {
        return check_id(id, "Note id");
    };
    let inside = mapping.folder.is_empty()
        || stem
            .strip_prefix(mapping.folder.as_str())
            .is_some_and(|rest| rest.starts_with('/'));
    match inside {
        true => check_id(stem, "Note id"),
        false => Err(Exit::config(format!(
            "{id} is not under {}/, the folder {} maps to the vault",
            mapping.folder,
            mapping.file.display()
        ))),
    }
}

// --- Resolution (D1) -------------------------------------------------------------------------

/// Where a command goes (D1, PRD-052 § 2), first match wins:
/// 1. `--server` with `--vault` (or the mapping's vault): the token stored for both;
///    `FLUFFMIND_URL` + `FLUFFMIND_TOKEN` (`env`);
/// 2. when the mapping names a `server`: the token stored for it, else a permission state (a
///    repo never makes a stored token travel to another origin);
/// 3. a server's token stored for the vault (an entry without a `service` mark);
/// 4. this computer's agent service: the entry Settings → Agents wrote (`service` set);
/// 5. else a permission state naming Settings → Agents.
///
/// `stored` is read only when needed (`FLUFFMIND_*` needs no config dir).
fn resolve(
    target: &Target,
    env: Option<(String, String)>,
    mapping: Option<&Mapping>,
    stored: impl FnOnce() -> Result<Credentials, Exit>,
) -> Result<Route, Exit> {
    let vault = target
        .vault
        .clone()
        .or_else(|| mapping.and_then(|m| m.vault.clone()));
    if let Some(vault) = vault.as_deref().filter(|v| !is_vault_ref(v)) {
        return Err(Exit::config(format!("--vault {vault:?} is not a vault id")));
    }
    if let Some(server) = &target.server {
        let origin = origin(server)?;
        let vault = vault.ok_or_else(|| {
            Exit::config("--server needs --vault <id> (or a .fluffmind.toml naming the vault)")
        })?;
        return stored()?.find(&origin, &vault).map(Route::from).ok_or_else(|| {
            Exit::config(format!(
                "No agent token for vault {vault} on {origin}: run `fluffmind agent login --server {origin} --vault {vault}`"
            ))
        });
    }
    if let Some((origin, token)) = env {
        if target.vault.is_some() {
            return Err(Exit::config(
                "FLUFFMIND_TOKEN names its vault itself: drop --vault, or give --server with it",
            ));
        }
        if let Some((file, vault)) = mapping.and_then(|m| Some((&m.file, m.vault.as_ref()?))) {
            warn(&format!(
                "{}: vault `{vault}` ignored: FLUFFMIND_URL and FLUFFMIND_TOKEN name their own vault",
                file.display()
            ));
        }
        return Ok(Route {
            origin,
            token,
            vault: None,
            service: None,
        });
    }
    let vault = vault.ok_or_else(|| {
        Exit::config("No target: give --server <origin> --vault <id>, set FLUFFMIND_URL and FLUFFMIND_TOKEN, or run in a repo whose .fluffmind.toml names the vault")
    })?;
    let stored = stored()?;
    let hint = mapping
        .filter(|m| m.vault.as_deref() == Some(vault.as_str()))
        .and_then(|m| Some((m.file.display(), m.server.as_deref()?)));
    if let Some((file, server)) = hint {
        return stored.find(server, &vault).map(Route::from).ok_or_else(|| {
            permission(
                format!("Settings → Agents on {server}: create an agent token for `{vault}` and give it to `fluffmind agent login --server {server} --vault {vault}` ({file} names that server; no token is stored for it), or give --server with the address of an instance you hold a token for"),
                "no-credential",
            )
        });
    }
    // A server's token first (D1), then this computer's agent service.
    for local in [false, true] {
        let found: Vec<&Credential> = stored
            .entries
            .iter()
            .filter(|c| c.vault == vault && c.service.is_some() == local)
            .collect();
        match found[..] {
            [] => continue,
            [one] => return Ok(Route::from(one)),
            _ => {
                let origins: Vec<&str> = found.iter().map(|c| c.origin.as_str()).collect();
                return Err(Exit::config(format!(
                    "Agent tokens for vault {vault} are stored for {}: give --server <origin>",
                    origins.join(", ")
                )));
            }
        }
    }
    Err(permission(
        format!("Settings → Agents: turn on agent access for `{vault}` (Fluffmind on this computer), or store a server's agent token with `fluffmind agent login --server <origin> --vault {vault}`"),
        "no-credential",
    ))
}

fn origin(input: &str) -> Result<String, Exit> {
    parse_origin(input).map_err(|e| Exit::config(format!("{input:?}: {e}")))
}

/// The flags' origin and vault, both or neither (`agent login` and `logout`).
fn flag_target(target: &Target) -> Result<Option<(String, String)>, Exit> {
    match (&target.server, &target.vault) {
        (Some(server), Some(vault)) => {
            if !is_vault_ref(vault) {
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

fn server(target: &Target, mapping: Option<&Mapping>) -> Result<Server, Exit> {
    // `--server` never reads the environment's token.
    let env = match target.server {
        Some(_) => None,
        None => process_env_target()?,
    };
    let route = resolve(target, env, mapping, || {
        load_credentials(&credentials_path()?)
    })?;
    Ok(Server {
        client: client(&route.origin)?,
        origin: route.origin,
        token: route.token,
        vault: route.vault,
        service: route.service,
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

impl Server {
    /// No answer: an outage (exit 3, retried later), except from an agent service the user
    /// turned off (`service = false`), a permission state (PRD-052 P2).
    fn unreachable(&self, failure: Failure) -> Exit {
        match (failure, self.service) {
            (Failure::Offline, Some(false)) => permission(
                "Settings → Agents: turn on the agent service, or open Fluffmind".into(),
                "service-off",
            ),
            (failure, _) => network(failure, &self.origin),
        }
    }

    /// No answer from a server, or from an agent service not turned off: an outage, which a
    /// write retries and then queues (card A7). A redirect or an answer too large is not one.
    fn outage(&self, failure: &Failure) -> bool {
        matches!(failure, Failure::Offline | Failure::Timeout) && self.service != Some(false)
    }

    /// One request. `Err`: an outage (no answer, or a gateway's 502–504, a relay's `offline` or
    /// `signed-out` included); `Ok(Err)`: no answer that is not one.
    async fn request(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<&Value>,
    ) -> Result<Result<(u16, Value), Exit>, Exit> {
        let body = body.map(|b| Bytes::from(serde_json::to_vec(b).unwrap_or_default()));
        let answer = match self
            .client
            .call(method, path, token, body, LIMITS.call)
            .await
        {
            Ok(answer) => answer,
            Err(failure) if self.outage(&failure) => return Err(network(failure, &self.origin)),
            Err(failure) => return Ok(Err(self.unreachable(failure))),
        };
        let (status, value) = (answer.status(), answer.json());
        match status {
            502..=504 => Err(self.error(status, value)),
            _ => Ok(Ok((status, value))),
        }
    }

    /// The server must be FluffMind with agent API `AGENT_API` or later (`/health`, no token).
    fn check(&self, status: u16, health: &Value) -> Result<(), Exit> {
        let origin = &self.origin;
        if status != 200 || health["app"] != "fluffmind" {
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

    /// `/health`, then the request with the token. `Err`: an outage (`request`).
    async fn attempt(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Outcome, Exit> {
        let checked = match self.request(Method::GET, "/health", None, None).await? {
            Ok((status, health)) => self.check(status, &health),
            Err(exit) => Err(exit),
        };
        if let Err(exit) = checked {
            return Ok(Err(exit));
        }
        Ok(
            match self.request(method, path, Some(&self.token), body).await? {
                Ok((status, value)) => match exit_code(status) {
                    OK => Ok(value),
                    _ => Err(self.error(status, value)),
                },
                Err(exit) => Err(exit),
            },
        )
    }

    async fn call(&self, method: Method, path: &str, body: Option<Value>) -> Outcome {
        self.attempt(method, path, body.as_ref())
            .await
            .unwrap_or_else(Err)
    }

    /// The exit of an HTTP status other than a success: the server's `{ error, reason? }`, or one
    /// naming where agent access is turned off.
    fn error(&self, status: u16, value: Value) -> Exit {
        Exit(
            exit_code(status),
            match value {
                Value::Object(map) if map.get("reason") == Some(&json!(AGENT_OFF)) => {
                    let vault = match &self.vault {
                        Some(vault) => format!("`{vault}`"),
                        None => "this vault".into(),
                    };
                    json!({
                        "error": format!("Settings → Agents: turn on agent access for {vault}"),
                        "reason": AGENT_OFF,
                    })
                }
                Value::Object(map) if map.get("error").is_some_and(Value::is_string) => {
                    Value::Object(map)
                }
                _ => json!({ "error": format!("{} answered HTTP {status}", self.origin) }),
            },
        )
    }
}

// --- Commands --------------------------------------------------------------------------------

/// What a `note` command sends: a read, or a change the outbox keeps through an outage.
// One per process: boxing the change would buy nothing.
#[allow(clippy::large_enum_variant)]
enum Call {
    Read(String),
    Change(Change),
}

async fn run_note(args: NoteArgs) -> Outcome {
    // Every check that needs no server first: a refused command sends nothing.
    let mapping = mapping_here()?;
    let mapping = mapping.as_ref();
    let call = match &args.command {
        NoteCommand::Read { id } => Call::Read(note_path(note_id(mapping, id)?, None)),
        NoteCommand::Write(write) => {
            let id = note_id(mapping, &write.id)?;
            let content = read_text(write.file.as_deref(), write.stdin)?.unwrap_or_default();
            let mut change = match &write.expect {
                Some(hash) => Change::new(Op::Write, id).base(check_hash(hash)?),
                None => Change::new(Op::Create, id),
            };
            change.text = Some(content);
            Call::Change(change)
        }
        NoteCommand::Create(create) => {
            let mut change = Change::new(Op::Create, note_id(mapping, &create.id)?);
            if let Some(template) = &create.template {
                change.template = Some(check_id(template, "Template")?.to_string());
            }
            change.text = read_text(create.file.as_deref(), create.stdin)?;
            Call::Change(change)
        }
        NoteCommand::Patch(patch) => {
            let mut change = Change::new(Op::Patch, note_id(mapping, &patch.id)?)
                .base(check_hash(&patch.expect)?);
            change.set = Some(parse_set(&patch.set)?);
            change.unset = patch.unset.clone();
            Call::Change(change)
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
            Call::Read(agent_path(&["notes"], &pairs))
        }
        NoteCommand::Search { query, limit } => {
            let limit = limit.map(|l| l.to_string());
            let mut pairs = vec![("q", query.as_str())];
            pairs.extend(limit.as_deref().map(|l| ("limit", l)));
            Call::Read(agent_path(&["notes", "search"], &pairs))
        }
        NoteCommand::Move { id, to } => {
            let mut change = Change::new(Op::Move, note_id(mapping, id)?);
            change.to = Some(note_id(mapping, to)?.to_string());
            Call::Change(change)
        }
        NoteCommand::History { id, before, limit } => {
            let before = before.map(|b| b.to_string());
            let limit = limit.map(|l| l.to_string());
            let mut pairs = vec![("id", note_id(mapping, id)?)];
            pairs.extend(before.as_deref().map(|b| ("before", b)));
            pairs.extend(limit.as_deref().map(|l| ("limit", l)));
            Call::Read(agent_path(&["versions"], &pairs))
        }
        NoteCommand::Restore {
            id,
            version,
            expect,
        } => {
            let mut change =
                Change::new(Op::Restore, note_id(mapping, id)?).base(check_hash(expect)?);
            change.version = Some(*version);
            Call::Change(change)
        }
    };
    let server = server(&args.target, mapping)?;
    // Changes that waited for an outage go first, oldest first (card A7); a failed flush never
    // stops the command.
    let outbox = Outbox::here();
    if let Some(outbox) = &outbox {
        let _ = outbox.flush(Which::Waiting, Some(&server.origin)).await;
    }
    match call {
        Call::Read(path) => server.call(Method::GET, &path, None).await,
        Call::Change(change) => outbox::send(&server, outbox.as_ref(), change, mapping).await,
    }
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
                .filter(|v| is_vault_ref(v))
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
                vault: Some(vault.clone()),
                service: None,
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
            let named = args.target.server.is_some() || args.target.vault.is_some();
            if !named && process_env_target()?.is_none() {
                let path = credentials_path()?;
                let stored: Vec<Value> = load_credentials(&path)?
                    .entries
                    .iter()
                    .map(|c| json!({ "origin": c.origin, "vault": c.vault }))
                    .collect();
                return Ok(json!({ "credentials": stored, "file": path.display().to_string() }));
            }
            let server = server(&args.target, mapping_here()?.as_ref())?;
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

    fn mapping(text: &str) -> Result<Mapping, u8> {
        parse_mapping(text, PathBuf::from(".fluffmind.toml")).map_err(|e| e.0)
    }

    /// Card A6: the mapping file holds no secret and only what it can be trusted with.
    #[test]
    fn the_mapping_file_is_checked() {
        assert_eq!(
            mapping("vault = \"docs\"\nfolder = \"foam/\"\nserver = \"https://A.example/\"\nother = 1\n"),
            Ok(Mapping {
                file: ".fluffmind.toml".into(),
                vault: Some("docs".into()),
                folder: "foam".into(),
                server: Some("https://a.example".into()),
            })
        );
        assert_eq!(mapping("").map(|m| m.folder), Ok(String::new()));
        for bad in [
            "vault = \"docs\"\ntoken = \"x\"",
            "vault = \"docs\"\n# fm_agent_0000_secret",
            "vault = \"fm_device_x\"",
            "vault = \"../x\"",
            "vault = 1",
            "folder = \"../x\"",
            "folder = \"/abs\"",
            "folder = \"a/.git\"",
            "folder = 1",
            "server = \"http://example.com\"",
            "server = \"https://a.example/path\"",
            "vault = ",
        ] {
            assert_eq!(mapping(bad).map(|_| ()), Err(CONFIG), "{bad}");
        }
    }

    #[test]
    fn repo_paths_map_to_note_ids_under_the_folder() {
        let foam = mapping("folder = \"foam\"").unwrap();
        let root = mapping("").unwrap();
        let id = |m: Option<&Mapping>, id| note_id(m, id).map_err(|e| e.0);
        assert_eq!(id(Some(&foam), "foam/board/x.md"), Ok("foam/board/x"));
        assert_eq!(id(Some(&foam), "foam/board/x"), Ok("foam/board/x"));
        assert_eq!(id(Some(&foam), "board/x.md"), Err(CONFIG));
        assert_eq!(id(Some(&foam), "foamy/x.md"), Err(CONFIG));
        assert_eq!(id(Some(&foam), "foam/../x.md"), Err(CONFIG));
        assert_eq!(id(Some(&root), "a/b.md"), Ok("a/b"));
        assert_eq!(
            id(None, "a/b.md"),
            Ok("a/b.md"),
            "no mapping: an id as given"
        );
        assert_eq!(id(None, "../b"), Err(CONFIG));
    }

    #[test]
    fn the_mapping_file_is_searched_up_to_the_repo_root() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("outer/repo");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("sub/deeper")).unwrap();
        std::fs::write(dir.path().join("outer/.fluffmind.toml"), "vault = \"x\"").unwrap();
        let found = |at: &Path| find_mapping(at, None).unwrap().and_then(|m| m.vault);
        assert_eq!(found(&repo.join("sub/deeper")), None, "never above .git");
        // Outside any repository (no `.git` up to `/`): a planted file picks nothing.
        assert_eq!(found(&dir.path().join("outer")), None);
        std::fs::write(repo.join(".fluffmind.toml"), "vault = \"docs\"").unwrap();
        assert_eq!(found(&repo.join("sub/deeper")), Some("docs".into()));
        // Never above the home folder, even inside a repository.
        let home = repo.join("sub");
        let in_home = find_mapping(&home.join("deeper"), Some(&home)).unwrap();
        assert_eq!(in_home, None);
        std::fs::write(home.join(".fluffmind.toml"), "vault = \"mine\"").unwrap();
        std::fs::create_dir(home.join(".git")).unwrap();
        let in_home = find_mapping(&home.join("deeper"), Some(&home)).unwrap();
        assert_eq!(in_home.and_then(|m| m.vault), Some("mine".into()));
        std::fs::write(repo.join(".fluffmind.toml"), "token = \"t\"").unwrap();
        assert!(find_mapping(&repo, None).is_err());
    }

    /// A symlink (to any file of the user's), a huge file or bad TOML: refused, and the error
    /// never quotes the file's text.
    #[test]
    fn the_mapping_file_is_a_small_regular_file_never_quoted() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        std::fs::create_dir(repo.join(".git")).unwrap();
        let file = repo.join(".fluffmind.toml");
        let error = || match find_mapping(repo, None) {
            Err(Exit(code, error)) => (code, error["error"].as_str().unwrap().to_string()),
            other => panic!("{other:?}"),
        };
        std::fs::write(
            &file,
            "vault = \"docs\"\naws_secret_access_key = wJalr XUtn\n",
        )
        .unwrap();
        let (code, message) = error();
        assert_eq!(code, CONFIG);
        assert!(message.ends_with("is not valid TOML (line 2)"), "{message}");
        assert!(!message.contains("wJalr"), "{message}");
        std::fs::write(
            &file,
            format!("vault = \"docs\"\n#{}\n", "x".repeat(64 * 1024)),
        )
        .unwrap();
        assert!(error().1.ends_with("is over 64 KiB"));
        #[cfg(unix)]
        {
            std::fs::remove_file(&file).unwrap();
            let secret = dir.path().join("credentials");
            std::fs::write(&secret, "vault = \"docs\"\n").unwrap();
            std::os::unix::fs::symlink(&secret, &file).unwrap();
            assert!(error().1.ends_with("not a symlink"));
        }
    }

    /// Card A6 (D1): flags, then env, then a token stored for the vault: the mapping's server
    /// only, else a server's, else the local agent service; else a permission state.
    #[test]
    fn resolution_takes_the_first_match() {
        let entry = |origin: &str, vault: &str, service: Option<bool>| Credential {
            origin: origin.into(),
            vault: vault.into(),
            token: format!("fm_agent_{origin}"),
            service,
        };
        let local = entry("http://127.0.0.1:8788", "docs", Some(true));
        let server = entry("https://s.example", "docs", None);
        let other = entry("https://o.example", "docs", None);
        let stored = |entries: &[&Credential]| {
            let entries = entries.iter().map(|c| (*c).clone()).collect();
            move || Ok(Credentials { entries })
        };
        let target = |server: Option<&str>, vault: Option<&str>| Target {
            server: server.map(Into::into),
            vault: vault.map(Into::into),
            pretty: false,
        };
        let docs = mapping("vault = \"docs\"").unwrap();
        let hinted = mapping("vault = \"docs\"\nserver = \"https://o.example\"").unwrap();
        let origin =
            |r: Result<Route, Exit>| r.map(|r| r.origin).map_err(|e| e.1["reason"].clone());
        let env = Some(("https://e.example".to_string(), "fm_agent_env".to_string()));

        // 4: only the agent service; 2: a server's token wins over it.
        let none = target(None, None);
        assert_eq!(
            origin(resolve(&none, None, Some(&docs), stored(&[&local]))),
            Ok(local.origin.clone())
        );
        assert_eq!(
            origin(resolve(
                &none,
                None,
                Some(&docs),
                stored(&[&local, &server])
            )),
            Ok(server.origin.clone())
        );
        // `--vault` alone does the same without a mapping file.
        let flag_vault = target(None, Some("docs"));
        assert_eq!(
            origin(resolve(&flag_vault, None, None, stored(&[&local]))),
            Ok(local.origin.clone())
        );
        // Two servers: ambiguous, exit 2; 3: the mapping's server picks one.
        let two = || stored(&[&server, &other]);
        assert!(resolve(&none, None, Some(&docs), two()).is_err());
        assert_eq!(
            origin(resolve(&none, None, Some(&hinted), two())),
            Ok(other.origin.clone())
        );
        // The mapping's server without a token for it: never another origin's.
        assert_eq!(
            origin(resolve(
                &none,
                None,
                Some(&hinted),
                stored(&[&server, &local])
            )),
            Err(json!("no-credential"))
        );
        // 1: `--server` (vault from the mapping) and the environment come first.
        let flag = target(Some("https://o.example"), None);
        assert_eq!(
            origin(resolve(&flag, None, Some(&docs), two())),
            Ok(other.origin.clone())
        );
        assert_eq!(
            origin(resolve(&none, env.clone(), Some(&hinted), two())),
            Ok("https://e.example".into())
        );
        // `--vault` with the environment's token (its own vault): refused.
        assert!(resolve(&flag_vault, env, None, two()).is_err());
        // 5: nothing stored for the vault.
        assert_eq!(
            origin(resolve(
                &none,
                None,
                Some(&docs),
                stored(&[&entry("https://s.example", "other", None)])
            )),
            Err(json!("no-credential"))
        );
        // No vault at all: config, credentials never read.
        let unread = || -> Result<Credentials, Exit> { panic!("read") };
        assert!(resolve(&none, None, None, unread).is_err());
        let route = resolve(&none, None, Some(&docs), stored(&[&local])).unwrap();
        assert_eq!(
            (route.vault.as_deref(), route.service),
            (Some("docs"), Some(true))
        );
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
