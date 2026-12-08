//! `fluffmind migrate-from-v1` (PLAN-043 R7): a v1 install (Node + Postgres, `VAULT_PATH` /
//! `WORKSPACES_ROOT`) to `fluffmind.toml` + `fluffmind.db`, once.
//!
//! Postgres is read through a plain `pg_dump` (`--data-only`, the default COPY format): the
//! binary needs no Postgres client, the dry run and the apply read the same rows, and the
//! old database can be gone by the time the new instance runs.
//!
//! `plan` computes every change and changes nothing; `apply` recomputes the plan and makes
//! exactly those changes, so the dry-run report is the apply report. Everything already
//! there is kept (a vault entry, an account, a grant): a second apply finds nothing to do.
//! No file is ever deleted: a mesh-live draft under `writers/<kind>/<id>/` moves to its
//! canonical path when that is free, else next to it as `name.conflict-<kind>-<id>.md`.
//! Only the owner used mesh-live (PRD-043 owner decision 6): the daemon state is ignored.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OpenFlags, OptionalExtension};

use crate::auth::{unix_now, Store, DB_FILE};
use crate::config::{
    canonical_root, check_roots, config_text, is_valid_id, load_auth, normalize_content_roots,
    raw_entries, save_config, with_auth, with_vault, Auth, RawEntry, VaultEntry, DEFAULT_VAULT_ID,
};
use crate::snapshot::GitMode;
use crate::team::{insert_password_link, valid_email, valid_name, Role, PASSWORD_LINK_SECS};
/// Writer kinds of ADR-017 (`apps/web/server/vault/writer-prefix.ts`).
const WRITER_KINDS: [&str; 3] = ["device", "agent", "user"];

/// What to migrate.
#[derive(Clone, Debug, Default)]
pub struct Source {
    /// Plain `pg_dump` of the v1 database: workspaces, users, members.
    pub dump: Option<PathBuf>,
    /// The v1 auth-off vault (`VAULT_PATH`): vault `default`.
    pub vault_path: Option<PathBuf>,
    /// `SYNC_MODE` of the auth-off vault (`git-live` when empty).
    pub sync_mode: String,
    /// Where the workspace folders are now (`WORKSPACES_ROOT`); `None` keeps the paths v1
    /// stored. The folder names are kept either way.
    pub workspaces_root: Option<PathBuf>,
    /// Base URL of the new instance, for the set-password links.
    pub url: String,
}

/// One change of the plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// A new `[[vaults]]` entry, with the v1 remote (no credentials).
    Vault(RawEntry, Option<String>),
    /// An existing entry's relative `path`, written as the absolute path it names.
    VaultPath {
        id: String,
        path: String,
    },
    /// `[auth] mode` (none, pin or password before) becomes `users`.
    AuthUsers {
        from: String,
    },
    User {
        email: String,
        name: String,
        admin: bool,
        disabled: bool,
    },
    Team(String),
    Member {
        team: String,
        email: String,
    },
    Grant {
        vault: String,
        email: String,
        role: Role,
    },
    /// A draft moved inside vault `vault` (folder `root`), vault-relative paths.
    Move {
        vault: String,
        root: PathBuf,
        from: String,
        to: String,
    },
}

fn git_name(git: GitMode) -> &'static str {
    match git {
        GitMode::Off => "off",
        GitMode::Commit => "commit",
        GitMode::Sync => "sync",
    }
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Vault(entry, remote) => {
                write!(
                    f,
                    "+ vault {} = {} (git {}",
                    entry.id,
                    entry.path,
                    git_name(entry.git)
                )?;
                if !entry.content_roots.is_empty() {
                    write!(f, ", content roots {}", entry.content_roots.join(", "))?;
                }
                if let Some(remote) = remote {
                    write!(f, ", remote {remote}")?;
                }
                write!(f, ")")
            }
            Self::VaultPath { id, path } => write!(f, "~ vault {id}: path = {path} (was relative)"),
            Self::AuthUsers { from } => write!(f, "~ [auth] mode {from} -> users (accounts)"),
            Self::User {
                email,
                name,
                admin,
                disabled,
            } => {
                write!(f, "+ user {email} ({name}")?;
                if *admin {
                    write!(f, ", admin")?;
                }
                if *disabled {
                    write!(f, ", disabled")?;
                }
                write!(f, ")")
            }
            Self::Team(name) => write!(f, "+ team {name}"),
            Self::Member { team, email } => write!(f, "+ {email} joins team {team}"),
            Self::Grant { vault, email, role } => {
                write!(f, "+ grant {} on vault {vault} to {email}", role.name())
            }
            Self::Move {
                vault, from, to, ..
            } => write!(f, "> vault {vault}: move {from} -> {to}"),
        }
    }
}

/// The plan: what apply does, and what the operator must do by hand.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub changes: Vec<Change>,
    /// `(vault, remote)`: v1 pushed with a GitHub App or a stored token.
    pub needs_credential: Vec<(String, String)>,
    /// `(vault, active v1 tokens)`: only their hashes exist, so they cannot be carried over.
    pub reissue_tokens: Vec<(String, usize)>,
    pub notes: Vec<String>,
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Changes ({}):", self.changes.len())?;
        if self.changes.is_empty() {
            writeln!(f, "  none: everything is already migrated")?;
        }
        for change in &self.changes {
            writeln!(f, "  {change}")?;
        }
        if !self.needs_credential.is_empty() {
            writeln!(f, "Vaults that need a Git credential (v1 pushed with a GitHub App or token; give the host's git an SSH deploy key or a credential helper):")?;
            for (vault, remote) in &self.needs_credential {
                writeln!(f, "  {vault}: {remote}")?;
            }
        }
        if !self.reissue_tokens.is_empty() {
            writeln!(
                f,
                "Vaults whose agent tokens must be re-issued (v1 kept only their hashes):"
            )?;
            for (vault, count) in &self.reissue_tokens {
                writeln!(f, "  {vault}: {count} token(s): fluffmind token create --vault {vault} --scope read|write --user <owner email>")?;
            }
        }
        if !self.notes.is_empty() {
            writeln!(f, "Notes ({}):", self.notes.len())?;
            for note in &self.notes {
                writeln!(f, "  - {note}")?;
            }
        }
        Ok(())
    }
}

/// What `apply` did: the report, and one single-use set-password link `(email, url)` per
/// active account it created.
#[derive(Debug)]
pub struct Applied {
    pub report: Report,
    pub links: Vec<(String, String)>,
}

// --- pg_dump reader ---------------------------------------------------------------------------

type Row = HashMap<String, Option<String>>;

fn unquote(name: &str) -> String {
    name.trim().trim_matches('"').replace("\"\"", "\"")
}

/// The v1 tables the migration reads, all in schema `public`.
const TABLES: [&str; 6] = [
    "user",
    "organization",
    "member",
    "workspace_config",
    "workspace_github_link",
    "workspace_agent_token",
];

/// The rows of the `COPY public.<table> … FROM stdin;` blocks of `TABLES`, by table name;
/// other tables and schemas are skipped, not kept in memory.
fn parse_dump(text: &str) -> Result<HashMap<String, Vec<Row>>, String> {
    if text.starts_with("PGDMP") {
        return Err("This is a pg_dump archive (-Fc): make a plain dump (pg_dump --data-only, no -F option)".into());
    }
    let mut tables: HashMap<String, Vec<Row>> = HashMap::new();
    let mut copies = 0;
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let Some((name, rest)) = line
            .strip_prefix("COPY ")
            .and_then(|rest| rest.split_once(" ("))
        else {
            continue;
        };
        let Some((columns, _)) = rest.split_once(") FROM stdin;") else {
            continue;
        };
        copies += 1;
        let (schema, name) = match name.rsplit_once('.') {
            Some((schema, name)) => (unquote(schema), unquote(name)),
            None => ("public".into(), unquote(name)),
        };
        let wanted = schema == "public" && TABLES.contains(&name.as_str());
        let columns: Vec<String> = columns.split(", ").map(unquote).collect();
        loop {
            let line = lines
                .next()
                .ok_or_else(|| format!("COPY {name}: the dump ends inside its data"))?;
            if line == "\\." {
                break;
            }
            if !wanted {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            if fields.len() != columns.len() {
                return Err(format!(
                    "COPY {name}: a row has {} fields, {} expected",
                    fields.len(),
                    columns.len()
                ));
            }
            let row = columns
                .iter()
                .cloned()
                .zip(fields.into_iter().map(copy_field))
                .map(|(column, value)| value.map(|v| (column, v)))
                .collect::<Result<Row, String>>()
                .map_err(|e| format!("COPY {name}: {e}"))?;
            tables.entry(name.clone()).or_default().push(row);
        }
    }
    if copies == 0 {
        return Err("The dump has no COPY data: make it with pg_dump's default plain format (not --inserts)".into());
    }
    if !tables.contains_key("workspace_config") && !tables.contains_key("user") {
        return Err("The dump has no rows of public.user or public.workspace_config: dump the v1 database (pg_dump --data-only <db>)".into());
    }
    Ok(tables)
}

/// One field of COPY's text format: `\N` is NULL; backslash escapes as Postgres writes them.
fn copy_field(raw: &str) -> Result<Option<String>, String> {
    if raw == "\\N" {
        return Ok(None);
    }
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'\\' || i + 1 == bytes.len() {
            out.push(bytes[i]);
            i += 1;
            continue;
        }
        let next = bytes[i + 1];
        i += 2;
        let digits = |i: &mut usize, radix: u32, max: usize| {
            let start = *i;
            while *i < bytes.len() && *i - start < max && (bytes[*i] as char).is_digit(radix) {
                *i += 1;
            }
            u8::from_str_radix(std::str::from_utf8(&bytes[start..*i]).unwrap_or("0"), radix)
                .ok()
                .filter(|_| *i > start)
        };
        out.push(match next {
            b'b' => 8,
            b'f' => 12,
            b'n' => b'\n',
            b'r' => b'\r',
            b't' => b'\t',
            b'v' => 11,
            b'0'..=b'7' => {
                i -= 1;
                digits(&mut i, 8, 3).ok_or("bad octal escape")?
            }
            b'x' => digits(&mut i, 16, 2).unwrap_or(b'x'),
            other => other,
        });
    }
    String::from_utf8(out)
        .map(Some)
        .map_err(|_| "a field is not UTF-8".into())
}

/// A Postgres `text[]` literal (`{foam,"my notes"}`); NULL elements are dropped.
fn parse_array(raw: &str) -> Result<Vec<String>, String> {
    let bad = || format!("\"{raw}\" is not an array literal");
    let inner = raw
        .strip_prefix('{')
        .and_then(|r| r.strip_suffix('}'))
        .ok_or_else(bad)?;
    let mut out = Vec::new();
    if inner.is_empty() {
        return Ok(out);
    }
    let mut chars = inner.chars().peekable();
    loop {
        let mut item = String::new();
        if chars.peek() == Some(&'"') {
            chars.next();
            loop {
                match chars.next().ok_or_else(bad)? {
                    '\\' => item.push(chars.next().ok_or_else(bad)?),
                    '"' => break,
                    c => item.push(c),
                }
            }
            out.push(item);
        } else {
            while let Some(&c) = chars.peek() {
                if c == ',' {
                    break;
                }
                item.push(c);
                chars.next();
            }
            if !item.trim().eq_ignore_ascii_case("NULL") {
                out.push(item.trim().to_string());
            }
        }
        match chars.next() {
            Some(',') => continue,
            None => return Ok(out),
            Some(_) => return Err(bad()),
        }
    }
}

// --- v1 data ----------------------------------------------------------------------------------

struct V1User {
    id: String,
    email: String,
    name: String,
    admin: bool,
    disabled: bool,
}

struct V1Workspace {
    org: String,
    path: String,
    remote: Option<String>,
    roots: String,
    sync_mode: String,
}

#[derive(Default)]
struct V1 {
    users: Vec<V1User>,
    /// `(org id, slug)`.
    orgs: Vec<(String, String)>,
    /// `(org id, user id, role)`.
    members: Vec<(String, String, String)>,
    workspaces: Vec<V1Workspace>,
    /// Org ids with a GitHub App or PAT link.
    github: HashSet<String>,
    /// Active agent tokens per org id.
    tokens: HashMap<String, usize>,
}

fn load_dump(file: &Path) -> Result<V1, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut tables = parse_dump(&text)?;
    let mut take = |table: &str| tables.remove(table).unwrap_or_default();
    let get = |row: &Row, column: &str| row.get(column).cloned().flatten();
    let need = |row: &Row, table: &str, column: &str| {
        get(row, column).ok_or_else(|| format!("COPY {table}: a row has no {column}"))
    };
    let mut v1 = V1::default();
    for row in take("user") {
        v1.users.push(V1User {
            id: need(&row, "user", "id")?,
            email: need(&row, "user", "email")?,
            name: get(&row, "name").unwrap_or_default(),
            admin: get(&row, "role").as_deref() == Some("admin"),
            disabled: get(&row, "disabled_at").is_some(),
        });
    }
    for row in take("organization") {
        v1.orgs.push((
            need(&row, "organization", "id")?,
            need(&row, "organization", "slug")?,
        ));
    }
    for row in take("member") {
        v1.members.push((
            need(&row, "member", "organization_id")?,
            need(&row, "member", "user_id")?,
            get(&row, "role").unwrap_or_default(),
        ));
    }
    for row in take("workspace_config") {
        v1.workspaces.push(V1Workspace {
            org: need(&row, "workspace_config", "organization_id")?,
            path: need(&row, "workspace_config", "vault_path")?,
            remote: get(&row, "git_remote_url").filter(|r| !r.trim().is_empty()),
            roots: get(&row, "content_roots").unwrap_or_else(|| "{}".into()),
            sync_mode: get(&row, "sync_mode").unwrap_or_default(),
        });
    }
    for row in take("workspace_github_link") {
        v1.github
            .insert(need(&row, "workspace_github_link", "organization_id")?);
    }
    for row in take("workspace_agent_token") {
        if get(&row, "revoked_at").is_none() {
            *v1.tokens
                .entry(need(&row, "workspace_agent_token", "organization_id")?)
                .or_default() += 1;
        }
    }
    Ok(v1)
}

/// The highest of the v1 roles in `raw` (Better Auth stores several comma-separated).
/// `member` and `admin` were not in the v1 role map, so they gave no note access: `None`.
fn map_role(raw: &str) -> Option<Role> {
    raw.split(',').filter_map(|r| Role::parse(r.trim())).max()
}

/// `url` without a `user:password@` part (an `scp`-style `git@host:path` has no secret).
fn without_credentials(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    match authority.rsplit_once('@') {
        Some((_, host)) => format!("{scheme}://{host}{path}"),
        None => url.to_string(),
    }
}

fn is_mesh(sync_mode: &str) -> bool {
    matches!(sync_mode.trim(), "mesh-live" | "mesh")
}

// --- Current state ----------------------------------------------------------------------------

/// What `fluffmind.db` already holds (emails and team names lowercased: both are NOCASE).
#[derive(Default)]
struct DbState {
    users: HashMap<String, i64>,
    admin: bool,
    teams: HashMap<String, i64>,
    members: HashSet<(i64, i64)>,
    /// `(vault, user id)` → role.
    grants: HashMap<(String, i64), String>,
}

fn db_state(conn: &Connection) -> Result<DbState, String> {
    let fail = |e: rusqlite::Error| format!("{DB_FILE}: {e}");
    let mut state = DbState::default();
    // A store from before team mode (R5a) has no user table yet.
    let teams_exist = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'user'",
            [],
            |_| Ok(()),
        )
        .optional()
        .map_err(fail)?
        .is_some();
    if !teams_exist {
        return Ok(state);
    }
    let query = |sql: &str, each: &mut dyn FnMut(&rusqlite::Row) -> rusqlite::Result<()>| {
        let mut statement = conn.prepare(sql)?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            each(row)?;
        }
        Ok::<_, rusqlite::Error>(())
    };
    query("SELECT id, email, admin FROM user", &mut |row| {
        let email: String = row.get(1)?;
        state.users.insert(email.to_lowercase(), row.get(0)?);
        state.admin |= row.get::<_, bool>(2)?;
        Ok(())
    })
    .map_err(fail)?;
    query("SELECT id, name FROM team", &mut |row| {
        let name: String = row.get(1)?;
        state.teams.insert(name.to_lowercase(), row.get(0)?);
        Ok(())
    })
    .map_err(fail)?;
    query("SELECT team_id, user_id FROM team_member", &mut |row| {
        state.members.insert((row.get(0)?, row.get(1)?));
        Ok(())
    })
    .map_err(fail)?;
    query(
        "SELECT vault, user_id, role FROM \"grant\" WHERE user_id IS NOT NULL",
        &mut |row| {
            state.grants.insert((row.get(0)?, row.get(1)?), row.get(2)?);
            Ok(())
        },
    )
    .map_err(fail)?;
    Ok(state)
}

/// Read-only: a dry run creates nothing, not even `fluffmind.db`.
fn read_db(data_dir: &Path) -> Result<DbState, String> {
    let file = data_dir.join(DB_FILE);
    if !file.exists() {
        return Ok(DbState::default());
    }
    let conn = Connection::open_with_flags(&file, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("{}: {e}", file.display()))?;
    db_state(&conn)
}

// --- Plan -------------------------------------------------------------------------------------

/// The dry run: every change apply would make, and nothing written.
pub fn plan(data_dir: &Path, source: &Source) -> Result<Report, String> {
    plan_with(data_dir, source, &read_db(data_dir)?)
}

fn absolute(path: &Path, what: &str, notes: &mut Vec<String>) -> Result<PathBuf, String> {
    let absolute = std::path::absolute(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if path.is_relative() {
        notes.push(format!(
            "{what} {} is relative: written as {} (fluffmind.toml needs absolute paths)",
            path.display(),
            absolute.display()
        ));
    }
    Ok(absolute)
}

struct Candidate<'a> {
    /// The v1 organization (none for the auth-off vault).
    org: Option<&'a str>,
    id: String,
    path: PathBuf,
    roots: Vec<String>,
    git: GitMode,
    remote: Option<String>,
}

fn plan_with(data_dir: &Path, source: &Source, db: &DbState) -> Result<Report, String> {
    if source.dump.is_none() && source.vault_path.is_none() {
        return Err("Nothing to migrate: pass --dump <file> and/or --vault-path <folder> (or set VAULT_PATH)".into());
    }
    let v1 = match &source.dump {
        Some(file) => load_dump(file)?,
        None => V1::default(),
    };
    let mut report = Report::default();
    let notes = &mut report.notes;
    let existing = raw_entries(&config_text(data_dir)?)?;

    // Entries already in fluffmind.toml: relative paths are written absolute, and one
    // `serve` would refuse (inside the data dir, …) is reported with what to do.
    let mut accepted: Vec<VaultEntry> = Vec::new();
    for raw in &existing {
        let path = data_dir.join(&raw.path);
        if Path::new(&raw.path).is_relative() {
            report.changes.push(Change::VaultPath {
                id: raw.id.clone(),
                path: canonical_root(&path)?.display().to_string(),
            });
        }
        let entry = VaultEntry {
            id: raw.id.clone(),
            path,
            ..Default::default()
        };
        match check_roots(std::slice::from_ref(&entry), Some(data_dir)) {
            Ok(()) => accepted.push(entry),
            Err(e) => notes.push(format!(
                "{e}. `fluffmind serve` refuses this entry until then"
            )),
        }
    }

    let mut candidates = Vec::new();
    let mut mesh = false;
    if let Some(vault) = &source.vault_path {
        let path = absolute(vault, "VAULT_PATH", notes)?;
        // v1 pushed the auth-off vault when its repository had a remote.
        let remote = std::fs::read_to_string(path.join(".git/config"))
            .is_ok_and(|config| config.contains("[remote "));
        mesh |= is_mesh(&source.sync_mode);
        candidates.push(Candidate {
            org: None,
            id: DEFAULT_VAULT_ID.into(),
            git: git_mode(&path, &source.sync_mode, remote),
            path,
            roots: Vec::new(),
            remote: None,
        });
    }
    let slugs: HashMap<&str, &str> = v1
        .orgs
        .iter()
        .map(|(id, slug)| (id.as_str(), slug.as_str()))
        .collect();
    for ws in &v1.workspaces {
        let Some(&slug) = slugs.get(ws.org.as_str()) else {
            notes.push(format!(
                "workspace of unknown organization {}: skipped",
                ws.org
            ));
            continue;
        };
        if !is_valid_id(slug) || slug == DEFAULT_VAULT_ID {
            notes.push(format!("workspace {slug}: its slug cannot be a vault id (letters, digits, \".\", \"_\", \"-\"; not \"{DEFAULT_VAULT_ID}\"): skipped"));
            continue;
        }
        let stored = PathBuf::from(&ws.path);
        let path = match (&source.workspaces_root, stored.file_name()) {
            (Some(root), Some(folder)) => absolute(root, "WORKSPACES_ROOT", notes)?.join(folder),
            _ => absolute(&stored, &format!("workspace {slug} path"), notes)?,
        };
        let roots = match parse_array(&ws.roots).and_then(normalize_content_roots) {
            Ok(roots) => roots,
            Err(e) => {
                notes.push(format!("workspace {slug}: content roots: {e}: skipped"));
                continue;
            }
        };
        let remote = ws.remote.as_deref().map(without_credentials);
        if remote.as_deref() != ws.remote.as_deref() {
            notes.push(format!(
                "workspace {slug}: credentials removed from the remote URL"
            ));
        }
        if v1.github.contains(&ws.org) {
            report.needs_credential.push((
                slug.to_string(),
                remote.clone().unwrap_or_else(|| "(no remote)".into()),
            ));
        }
        mesh |= is_mesh(&ws.sync_mode);
        candidates.push(Candidate {
            org: Some(&ws.org),
            id: slug.to_string(),
            git: git_mode(&path, &ws.sync_mode, remote.is_some()),
            path,
            roots,
            remote,
        });
    }

    // Org id → vault id, for the grants and tokens: only a vault this run writes, or one
    // already there for the same folder (an existing id on another folder gets no grant). A
    // re-run once a missing folder is back adds the entry and its grants.
    let mut vault_of: HashMap<&str, &str> = HashMap::new();
    for Candidate {
        org,
        id,
        path,
        roots,
        git,
        remote,
    } in &candidates
    {
        let (id, path, git) = (id.as_str(), path.as_path(), *git);
        if !path.is_dir() {
            report.notes.push(format!(
                "vault {id}: folder {} not found: not written (re-run once it is there)",
                path.display()
            ));
            continue;
        }
        if git == GitMode::Off && !path.join(".git").exists() {
            report
                .notes
                .push(format!("vault {id}: no .git folder: Git snapshot off"));
        }
        if let Some(old) = existing.iter().find(|e| e.id == id) {
            let same = canonical_root(&data_dir.join(&old.path))? == canonical_root(path)?;
            if !same {
                report.notes.push(format!(
                    "vault {id}: fluffmind.toml already has this id for {}: kept, v1 folder {} not migrated and no grant given",
                    old.path,
                    path.display()
                ));
                continue;
            }
        } else {
            let entry = VaultEntry {
                id: id.to_string(),
                path: path.to_path_buf(),
                ..Default::default()
            };
            let mut all = accepted.clone();
            all.push(entry.clone());
            if let Err(e) = check_roots(&all, Some(data_dir)) {
                report.notes.push(format!("{e}: not written"));
                continue;
            }
            accepted.push(entry);
            report.changes.push(Change::Vault(
                RawEntry {
                    id: id.to_string(),
                    path: path.display().to_string(),
                    content_roots: roots.clone(),
                    git,
                    ..Default::default()
                },
                remote.clone(),
            ));
        }
        if let Some(org) = org {
            vault_of.insert(org, id);
        }
        flatten(&mut report, id, path)?;
    }
    if mesh {
        report.notes.push("mesh-live: daemon state (sync-data, data/daemon) is ignored and left on disk; only the owner used it (owner decision 6)".into());
    }

    plan_accounts(&mut report, &v1, &vault_of, db, &load_auth(data_dir)?);
    for (org, count) in &v1.tokens {
        if let Some(vault) = vault_of.get(org.as_str()) {
            report.reissue_tokens.push((vault.to_string(), *count));
        }
    }
    report.reissue_tokens.sort();
    Ok(report)
}

/// v1 sync mode → snapshot mode: mesh-live never committed; git-live committed (and pushed
/// with a remote). No `.git` → off (the snapshot never `git init`s).
fn git_mode(path: &Path, sync_mode: &str, remote: bool) -> GitMode {
    if is_mesh(sync_mode) || !path.join(".git").exists() {
        GitMode::Off
    } else if remote {
        GitMode::Sync
    } else {
        GitMode::Commit
    }
}

/// Accounts need `[auth] mode = "users"`: an open instance or a solo lock switches to it.
fn plan_accounts(
    report: &mut Report,
    v1: &V1,
    vault_of: &HashMap<&str, &str>,
    db: &DbState,
    auth: &Auth,
) {
    if v1.users.is_empty() {
        return;
    }
    let notes = &mut report.notes;
    let changes = &mut report.changes;
    let from = match auth {
        Auth::Users => None,
        Auth::Open => Some("none"),
        Auth::Solo(lock) => Some(lock.secret.name()),
    };
    if let Some(from) = from {
        changes.push(Change::AuthUsers { from: from.into() });
        if from != "none" {
            notes.push(format!("the {from} lock is replaced by accounts: everyone signs in with an email and a password (any bind; serve it over HTTPS)"));
        }
    }
    let mut emails: HashMap<&str, String> = HashMap::new();
    let mut planned: HashSet<String> = HashSet::new();
    let mut admin = db.admin;
    for user in &v1.users {
        let Ok(email) = valid_email(&user.email) else {
            notes.push(format!("v1 user {}: invalid email: skipped", user.id));
            continue;
        };
        emails.insert(&user.id, email.clone());
        let key = email.to_lowercase();
        if db.users.contains_key(&key) || !planned.insert(key) {
            continue;
        }
        let name = valid_name(&user.name, "")
            .unwrap_or_else(|_| email.split('@').next().unwrap_or("user").to_string());
        admin |= user.admin && !user.disabled;
        changes.push(Change::User {
            email,
            name,
            admin: user.admin,
            disabled: user.disabled,
        });
    }
    if !admin {
        notes.push("no active admin among the v1 users: on the first `fluffmind serve`, set FLUFFMIND_ADMIN_EMAIL (an email no migrated account uses) and FLUFFMIND_ADMIN_PASSWORD".into());
    }
    for (org, slug) in &v1.orgs {
        let team = db.teams.get(&slug.to_lowercase()).copied();
        if valid_name(slug, "").is_err() {
            notes.push(format!(
                "organization {slug}: not a valid team name: no team"
            ));
            continue;
        }
        if team.is_none() {
            changes.push(Change::Team(slug.clone()));
        }
        for (_, user, role) in v1.members.iter().filter(|(o, _, _)| o == org) {
            let Some(email) = emails.get(user.as_str()) else {
                continue;
            };
            let id = db.users.get(&email.to_lowercase()).copied();
            if !matches!((team, id), (Some(t), Some(u)) if db.members.contains(&(t, u))) {
                changes.push(Change::Member {
                    team: slug.clone(),
                    email: email.clone(),
                });
            }
            let Some(&vault) = vault_of.get(org.as_str()) else {
                continue;
            };
            let Some(role) = map_role(role) else {
                notes.push(format!(
                    "{email}: v1 role \"{role}\" on {slug} gave no note access: no grant"
                ));
                continue;
            };
            match id.and_then(|u| db.grants.get(&(vault.to_string(), u))) {
                None => changes.push(Change::Grant {
                    vault: vault.to_string(),
                    email: email.clone(),
                    role,
                }),
                Some(current) if current != role.name() => notes.push(format!(
                    "{email}: kept the grant {current} on vault {vault} (v1 role {})",
                    role.name()
                )),
                Some(_) => {}
            }
        }
    }
    notes.push(
        "pinned notes: v1 kept them in each browser, not in Postgres: nothing to migrate".into(),
    );
}

// --- Drafts -----------------------------------------------------------------------------------

/// Regular files under `dir` (symlinks are never followed), `/`-joined paths relative to
/// it, sorted.
fn files_under(dir: &Path, notes: &mut Vec<String>) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut stack = vec![(dir.to_path_buf(), String::new())];
    while let Some((folder, prefix)) = stack.pop() {
        let entries =
            std::fs::read_dir(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("{}: {e}", folder.display()))?;
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                notes.push(format!(
                    "{}: not a UTF-8 name: left in place",
                    entry.path().display()
                ));
                continue;
            };
            let rel = format!("{prefix}{name}");
            if kind.is_dir() {
                stack.push((entry.path(), format!("{rel}/")));
            } else if kind.is_file() {
                out.push(rel);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// `notes/a.md` + `device-solo` → `notes/a.conflict-device-solo.md`.
fn conflict_name(rel: &str, writer: &str) -> String {
    let (dir, file) = rel.rsplit_once('/').map_or(("", rel), |(d, f)| (d, f));
    let file = match file.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem}.conflict-{writer}.{ext}"),
        _ => format!("{file}.conflict-{writer}"),
    };
    match dir {
        "" => file,
        dir => format!("{dir}/{file}"),
    }
}

fn same_bytes(a: &Path, b: &Path) -> bool {
    matches!((std::fs::read(a), std::fs::read(b)), (Ok(a), Ok(b)) if a == b)
}

/// Anything at `path`, a dangling symlink included (`exists()` follows links, and `rename`
/// would replace one).
fn occupied(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// A draft may land at vault-relative `rel` only through real folders of the vault: no
/// `.git` segment, and no existing ancestor that is a symlink or not a folder (it could
/// lead out of the vault). Missing folders are created by apply.
fn safe_target(root: &Path, rel: &str) -> Result<(), String> {
    let segments: Vec<&str> = rel.split('/').collect();
    if segments.contains(&".git") {
        return Err("its target is inside .git".into());
    }
    let mut dir = root.to_path_buf();
    for segment in &segments[..segments.len() - 1] {
        dir.push(segment);
        match std::fs::symlink_metadata(&dir) {
            Err(_) => break,
            Ok(meta) if meta.is_symlink() => {
                return Err(format!("its target crosses the symlink {}", dir.display()))
            }
            Ok(meta) if !meta.is_dir() => {
                return Err(format!("its target crosses the file {}", dir.display()))
            }
            Ok(_) => {}
        }
    }
    Ok(())
}

/// Plans the moves of the mesh-live drafts of vault `vault` (ADR-017 layout): canonical
/// path free → moved there; taken by the same bytes → left in place; taken by other bytes
/// → moved next to it as `name.conflict-<kind>-<id>.ext`.
fn flatten(report: &mut Report, vault: &str, root: &Path) -> Result<(), String> {
    // Targets planned in this run, with the draft that takes each.
    let mut taken: HashMap<String, PathBuf> = HashMap::new();
    let is_link = |path: &Path| std::fs::symlink_metadata(path).is_ok_and(|m| m.is_symlink());
    if is_link(&root.join("writers")) {
        return Ok(());
    }
    for kind in WRITER_KINDS {
        let dir = root.join("writers").join(kind);
        // A link could lead out of the vault: never followed.
        if is_link(&dir) {
            continue;
        }
        let Ok(writers) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut ids: Vec<String> = writers
            .filter_map(Result::ok)
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| e.file_name().to_str().map(str::to_string))
            .collect();
        ids.sort();
        for id in ids {
            let prefix = format!("writers/{kind}/{id}");
            let writer = format!("{kind}-{id}");
            for rel in files_under(&root.join(&prefix), &mut report.notes)? {
                let from = format!("{prefix}/{rel}");
                let draft = root.join(&from);
                if rel.starts_with("writers/") {
                    report.notes.push(format!(
                        "vault {vault}: {from} would land in writers/ again: left in place"
                    ));
                    continue;
                }
                if let Err(why) = safe_target(root, &rel) {
                    report
                        .notes
                        .push(format!("vault {vault}: {from}: {why}: left in place"));
                    continue;
                }
                let occupant = |target: &str| {
                    taken.get(target).cloned().or_else(|| {
                        let path = root.join(target);
                        occupied(&path).then_some(path)
                    })
                };
                let to = match occupant(&rel) {
                    None => rel,
                    Some(canonical) if same_bytes(&draft, &canonical) => {
                        report
                            .notes
                            .push(format!("vault {vault}: {from} equals {rel}: left in place"));
                        continue;
                    }
                    Some(_) => {
                        let conflict = conflict_name(&rel, &writer);
                        match occupant(&conflict) {
                            None => conflict,
                            Some(kept) if same_bytes(&draft, &kept) => {
                                report.notes.push(format!("vault {vault}: {from} is already kept as {conflict}: left in place"));
                                continue;
                            }
                            Some(_) => {
                                report.notes.push(format!("vault {vault}: {from} differs from {rel} and {conflict}: left in place"));
                                continue;
                            }
                        }
                    }
                };
                taken.insert(to.clone(), draft);
                report.changes.push(Change::Move {
                    vault: vault.to_string(),
                    root: root.to_path_buf(),
                    from,
                    to,
                });
            }
        }
    }
    Ok(())
}

// --- Apply ------------------------------------------------------------------------------------

/// `text` with `remote` set on the `[[vaults]]` entry `id`.
fn with_remote(text: &str, id: &str, remote: &str) -> Result<String, String> {
    let mut doc: toml_edit::DocumentMut = text.parse().map_err(|e| format!("{e}"))?;
    if let Some(tables) = doc
        .get_mut("vaults")
        .and_then(toml_edit::Item::as_array_of_tables_mut)
    {
        for table in tables.iter_mut() {
            if table.get("id").and_then(|v| v.as_str()) == Some(id) {
                table.insert("remote", toml_edit::value(remote));
            }
        }
    }
    Ok(doc.to_string())
}

/// Makes the changes of the plan (recomputed now): `fluffmind.toml` first, then
/// `fluffmind.db` in one transaction, then the draft moves, which never replace a file.
pub fn apply(data_dir: &Path, source: &Source) -> Result<Applied, String> {
    let store = Store::open(data_dir)?;
    let report = plan_with(data_dir, source, &db_state(&store.conn())?)?;

    let before = config_text(data_dir)?;
    let mut text = before.clone();
    for change in &report.changes {
        match change {
            Change::VaultPath { id, path } => {
                let mut raw = raw_entries(&text)?
                    .into_iter()
                    .find(|e| e.id == *id)
                    .ok_or_else(|| format!("vault {id} left fluffmind.toml: re-run"))?;
                raw.path = path.clone();
                text = with_vault(&text, &raw)?;
            }
            Change::Vault(entry, remote) => {
                text = with_vault(&text, entry)?;
                if let Some(remote) = remote {
                    text = with_remote(&text, &entry.id, remote)?;
                }
            }
            Change::AuthUsers { .. } => text = with_auth(&text, "users", None)?,
            _ => {}
        }
    }
    if text != before {
        save_config(data_dir, &text)?;
    }

    let mut links = Vec::new();
    {
        let fail = |e: rusqlite::Error| format!("{DB_FILE}: {e}");
        let mut conn = store.conn();
        let tx = conn.transaction().map_err(fail)?;
        let now = unix_now();
        for change in &report.changes {
            match change {
                Change::User {
                    email,
                    name,
                    admin,
                    disabled,
                } => {
                    tx.execute(
                        "INSERT INTO user (email, name, admin, disabled, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                        params![email, name, admin, disabled, now],
                    )
                    .map_err(fail)?;
                    if !disabled {
                        let token = insert_password_link(
                            &tx,
                            tx.last_insert_rowid(),
                            now + PASSWORD_LINK_SECS,
                        )?;
                        let url = source.url.trim_end_matches('/');
                        links.push((email.clone(), format!("{url}/password/{token}")));
                    }
                }
                Change::Team(name) => {
                    tx.execute("INSERT INTO team (name) VALUES (?1)", [name])
                        .map_err(fail)?;
                }
                Change::Member { team, email } => {
                    tx.execute(
                        "INSERT OR IGNORE INTO team_member (team_id, user_id) \
                         SELECT t.id, u.id FROM team t, user u WHERE t.name = ?1 AND u.email = ?2",
                        params![team, email],
                    )
                    .map_err(fail)?;
                }
                Change::Grant { vault, email, role } => {
                    tx.execute(
                        "INSERT INTO \"grant\" (vault, user_id, role) SELECT ?1, id, ?3 FROM user WHERE email = ?2",
                        params![vault, email, role.name()],
                    )
                    .map_err(fail)?;
                }
                _ => {}
            }
        }
        tx.commit().map_err(fail)?;
    }

    for change in &report.changes {
        if let Change::Move { root, from, to, .. } = change {
            move_draft(root, from, to)?;
        }
    }
    Ok(Applied { report, links })
}

/// One planned move, with the plan's checks run again (the vault may have changed since):
/// never onto anything, never through a link or out of the vault.
fn move_draft(root: &Path, from: &str, to: &str) -> Result<(), String> {
    let changed = |why: String| format!("{why} since the plan: nothing was moved; re-run");
    safe_target(root, to).map_err(changed)?;
    let (from, to) = (root.join(from), root.join(to));
    if occupied(&to) {
        return Err(changed(format!("{} appeared", to.display())));
    }
    let parent = to.parent().unwrap_or(root);
    std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let real = |p: &Path| std::fs::canonicalize(p).map_err(|e| format!("{}: {e}", p.display()));
    if !real(parent)?.starts_with(real(root)?) {
        return Err(changed(format!("{} left the vault", parent.display())));
    }
    std::fs::rename(&from, &to).map_err(|e| format!("{}: {e}", from.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_fields_unescape_as_postgres_writes_them() {
        assert_eq!(copy_field("\\N").unwrap(), None);
        assert_eq!(copy_field("plain").unwrap().as_deref(), Some("plain"));
        assert_eq!(
            copy_field("a\\tb\\nc\\\\d").unwrap().as_deref(),
            Some("a\tb\nc\\d")
        );
        assert_eq!(copy_field("\\101\\x42").unwrap().as_deref(), Some("AB"));
        assert_eq!(
            copy_field("caf\u{e9}").unwrap().as_deref(),
            Some("caf\u{e9}")
        );
        assert!(copy_field("\\377").is_err(), "not UTF-8");
    }

    #[test]
    fn dumps_without_copy_data_are_refused() {
        assert!(parse_dump("PGDMP\0…").unwrap_err().contains("plain dump"));
        assert!(parse_dump("INSERT INTO public.\"user\" VALUES ('a');\n")
            .unwrap_err()
            .contains("--inserts"));
        let short = "COPY public.member (id, role) FROM stdin;\nm1\n\\.\n";
        assert!(parse_dump(short)
            .unwrap_err()
            .contains("1 fields, 2 expected"));
        let open = "COPY public.member (id) FROM stdin;\nm1\n";
        assert!(parse_dump(open).unwrap_err().contains("ends inside"));
        let quoted = "COPY public.\"user\" (id, \"email\") FROM stdin;\nu1\ta@b.c\n\\.\n";
        let tables = parse_dump(quoted).unwrap();
        assert_eq!(tables["user"][0]["email"].as_deref(), Some("a@b.c"));
        // Only the v1 tables of schema public are kept.
        let other = format!(
            "COPY x.\"user\" (id, email) FROM stdin;\nu9\tz@b.c\n\\.\n\
             COPY public.account (id, password) FROM stdin;\na1\tsecret\n\\.\n{quoted}"
        );
        let tables = parse_dump(&other).unwrap();
        assert_eq!(tables.len(), 1, "{:?}", tables.keys());
        assert_eq!(tables["user"].len(), 1);
        let none = "COPY public.account (id) FROM stdin;\na1\n\\.\n";
        assert!(parse_dump(none)
            .unwrap_err()
            .contains("no rows of public.user"));
    }

    #[test]
    fn array_literals_parse() {
        assert_eq!(parse_array("{}").unwrap(), Vec::<String>::new());
        assert_eq!(
            parse_array("{foam,\"my notes\",NULL,\"a\\\"b\"}").unwrap(),
            ["foam", "my notes", "a\"b"]
        );
        assert!(parse_array("foam").is_err());
        assert!(parse_array("{\"open}").is_err());
    }

    #[test]
    fn roles_map_to_the_highest_known_one() {
        assert_eq!(map_role("owner"), Some(Role::Owner));
        assert_eq!(map_role("read, write"), Some(Role::Write));
        assert_eq!(map_role("member"), None);
        assert_eq!(map_role("admin"), None);
    }

    #[test]
    fn remotes_lose_their_credentials() {
        assert_eq!(
            without_credentials("https://x-access-token:s3cret@github.com/o/r.git"),
            "https://github.com/o/r.git"
        );
        assert_eq!(
            without_credentials("https://github.com/o/r.git"),
            "https://github.com/o/r.git"
        );
        assert_eq!(
            without_credentials("git@github.com:o/r.git"),
            "git@github.com:o/r.git"
        );
    }

    #[test]
    fn conflict_names_keep_the_extension() {
        assert_eq!(
            conflict_name("a.md", "device-solo"),
            "a.conflict-device-solo.md"
        );
        assert_eq!(
            conflict_name("notes/b.c.md", "agent-t1"),
            "notes/b.c.conflict-agent-t1.md"
        );
        assert_eq!(conflict_name("README", "user-u"), "README.conflict-user-u");
        assert_eq!(
            conflict_name(".hidden", "user-u"),
            ".hidden.conflict-user-u"
        );
    }

    fn moves(report: &Report) -> Vec<(String, String)> {
        report
            .changes
            .iter()
            .filter_map(|c| match c {
                Change::Move { from, to, .. } => Some((from.clone(), to.clone())),
                _ => None,
            })
            .collect()
    }

    fn draft(root: &Path, rel: &str, text: &str) {
        let path = root.join("writers/device/a").join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn drafts_never_land_on_a_link_through_a_link_or_a_file_or_in_git() {
        use std::os::unix::fs::symlink;
        let outside = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        // A dangling link at the canonical path is taken: the draft becomes a conflict copy.
        symlink(outside.path().join("gone.md"), root.join("dangling.md")).unwrap();
        draft(root, "dangling.md", "mine");
        // A linked folder could lead out of the vault; a file is no folder; .git is Git's.
        symlink(outside.path(), root.join("linked")).unwrap();
        draft(root, "linked/n.md", "out");
        std::fs::write(root.join("file.md"), "x").unwrap();
        draft(root, "file.md/n.md", "under a file");
        draft(root, ".git/hooks/post-commit", "#!/bin/sh");
        draft(root, "deep/.git/config", "[core]");

        let mut report = Report::default();
        flatten(&mut report, "v", root).unwrap();
        assert_eq!(
            moves(&report),
            [(
                "writers/device/a/dangling.md".into(),
                "dangling.conflict-device-a.md".into()
            )]
        );
        let notes = report.notes.join("\n");
        assert!(notes.contains("crosses the symlink"), "{notes}");
        assert!(notes.contains("crosses the file"), "{notes}");
        assert_eq!(notes.matches("inside .git").count(), 2, "{notes}");
        assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn apply_checks_each_move_again() {
        use std::os::unix::fs::symlink;
        let outside = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (data, vault) = (dir.path().join("data"), dir.path().join("vault"));
        draft(&vault, "a.md", "a");
        let source = Source {
            vault_path: Some(vault.clone()),
            sync_mode: "mesh-live".into(),
            ..Default::default()
        };
        assert_eq!(moves(&plan(&data, &source).unwrap()).len(), 1);
        // A link appears at the target after the plan: apply replans and keeps it.
        symlink(outside.path().join("gone.md"), vault.join("a.md")).unwrap();
        let applied = apply(&data, &source).unwrap();
        assert_eq!(moves(&applied.report)[0].1, "a.conflict-device-a.md");
        assert!(std::fs::symlink_metadata(vault.join("a.md"))
            .unwrap()
            .is_symlink());

        // Between the plan and a move: a link at the target, or on the way.
        draft(&vault, "c.md", "c");
        draft(&vault, "sub/b.md", "b");
        symlink(outside.path().join("gone.md"), vault.join("c.md")).unwrap();
        let err = move_draft(&vault, "writers/device/a/c.md", "c.md").unwrap_err();
        assert!(err.contains("appeared since the plan"), "{err}");
        symlink(outside.path(), vault.join("sub")).unwrap();
        let err = move_draft(&vault, "writers/device/a/sub/b.md", "sub/b.md").unwrap_err();
        assert!(err.contains("crosses the symlink"), "{err}");
        assert!(vault.join("writers/device/a/c.md").exists());
        assert!(vault.join("writers/device/a/sub/b.md").exists());
        assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
    }

    #[test]
    fn two_writers_never_take_the_same_path() {
        let root = tempfile::tempdir().unwrap();
        for (writer, text) in [("device/a", "one"), ("device/b", "two"), ("user/c", "one")] {
            let dir = root.path().join("writers").join(writer);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("n.md"), text).unwrap();
        }
        let mut report = Report::default();
        flatten(&mut report, "v", root.path()).unwrap();
        let moves: Vec<(String, String)> = report
            .changes
            .iter()
            .map(|c| match c {
                Change::Move { from, to, .. } => (from.clone(), to.clone()),
                other => panic!("{other}"),
            })
            .collect();
        assert_eq!(
            moves,
            [
                ("writers/device/a/n.md".into(), "n.md".into()),
                (
                    "writers/device/b/n.md".into(),
                    "n.conflict-device-b.md".into()
                ),
            ]
        );
        assert!(report.notes[0].contains("writers/user/c/n.md equals n.md"));
    }
}
