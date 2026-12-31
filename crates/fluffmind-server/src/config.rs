//! Vault list (PRD-043): `<data dir>/fluffmind.toml`, or one `--vault` folder.
//!
//! ```toml
//! [[vaults]]
//! id = "default"
//! path = "/srv/notes"   # a folder outside the data dir (`check_roots`): absolute, or `../…`
//! content_roots = ["foam"]   # optional (ADR-012); omitted or [] = the whole folder
//! templates = "meta/templates"   # optional (PRD-049): `templates`, or `<first root>/templates`
//! git = "commit"   # optional snapshot (R3): "off" (default) | "commit" | "sync"
//! git_init = true  # optional: allow `git init` when the folder is in no repository
//! remote = "git@github.com:owner/notes.git"   # a GitHub vault (`github.rs`), with:
//! branch = "main"
//! update = "notify"      # optional: "auto" (default) | "notify"
//! update_interval = 10   # optional: minutes between fetches (5 when absent)
//! modules = ["webdav"]   # optional (ADR-031): modules switched on for this vault (its owners)
//! history_days = 90   # optional (ADR-036): days note versions are kept, 0 = unlimited;
//!                     # absent = 30 with git / GitHub, else unlimited
//!
//! [[vaults.sync]]        # optional (ADR-031 § 2): a sync target of the vault above
//! id = "nas"
//! kind = "webdav"        # a sync module's id
//! mode = "backup"        # "backup" | "sync" (one two-way source per vault, B3a)
//! interval = 5           # optional: minutes between runs (5 when absent)
//! url = "https://…"      # the module's non-secret settings (secrets live in fluffmind.db)
//!
//! [modules]            # optional (ADR-031, `modules.rs`): the instance allowlist (admins)
//! enabled = ["webdav"]
//!
//! [auth]               # optional solo lock (R4b), written by `fluffmind set-pin|set-password`
//! mode = "password"    # "none" (default) | "pin" (loopback only) | "password" | "users"
//! hash = "$argon2id$…"   # pin / password only; `users` keeps accounts in fluffmind.db (R5a)
//! pin_length = 6       # pin only (UI-9): the lock page's digit fields (6 when absent)
//!
//! [forward_auth]       # optional, with pin / password / users (R5b, `forward.rs`)
//! header = "Remote-Email"
//! trusted_proxies = ["172.16.0.0/12"]
//!
//! [setup]              # written with the first vault edit
//! default_vault = false   # never create vault `notes` again (`ensure_default_vault`)
//! ```
//!
//! In mode `users` an admin edits the `[[vaults]]` entries from the API (`team.rs`):
//! `with_vault` / `without_vault` change one entry and keep the rest of the file.
//!
//! A data dir that never had a vault gets vault `notes` on `serve` (`ensure_default_vault`).

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::ErrorKind;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::auth::{check_hash, Lock, Secret, MAX_PIN_FIELDS};
use crate::forward::ForwardAuth;
use crate::github;
use crate::snapshot::{GitMode, UpdateMode};

/// Vault id of a `--vault` folder; also the Node server's auth-off workspace id.
pub const DEFAULT_VAULT_ID: &str = "default";

pub const CONFIG_FILE: &str = "fluffmind.toml";

/// Id of the vault a fresh install starts with (`ensure_default_vault`).
pub const FIRST_VAULT_ID: &str = "notes";

/// `[setup] default_vault` of `fluffmind.toml`: `false` once a vault was configured.
const SETUP_TABLE: &str = "setup";
const DEFAULT_VAULT_KEY: &str = "default_vault";
/// `[setup] default_modules`: `false` once `ensure_default_modules` ran.
const DEFAULT_MODULES_KEY: &str = "default_modules";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VaultEntry {
    pub id: String,
    /// Display name (the vault switcher, PRD-044 UI-3); the id when absent.
    pub name: Option<String>,
    pub path: PathBuf,
    /// Normalized vault-relative folders the index sees; empty = all.
    pub content_roots: Vec<String>,
    /// The templates folder as written (`normalize_templates`); `None` = the default
    /// (`templates_folder`).
    pub templates: Option<String>,
    pub git: GitMode,
    pub git_init: bool,
    /// A GitHub vault (`github.rs`): the repository it was cloned from.
    pub remote: Option<GitRemote>,
    /// The modules switched on for this vault (ADR-031 § 1), as written: an id the instance
    /// does not allow (or does not know) is kept and inactive (`modules.rs`).
    pub modules: Vec<String>,
    /// Its sync targets (`[[vaults.sync]]`, ADR-031 § 2), in file order.
    pub sync: Vec<SyncTarget>,
    /// Days note versions are kept (ADR-036 § 8), as written: `0` = unlimited, `None` = the
    /// default (`history_retention`).
    pub history_days: Option<u32>,
}

/// How a sync target runs (PRD-050 B1a).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SyncMode {
    /// One way: local → remote; the remote is never read but to compare.
    #[default]
    Backup,
    /// Two ways, three-way compare against the last synced state.
    Sync,
}

impl SyncMode {
    pub fn name(self) -> &'static str {
        match self {
            Self::Backup => "backup",
            Self::Sync => "sync",
        }
    }
}

/// Minutes between two runs of a target without `interval` (B6a).
pub const DEFAULT_SYNC_INTERVAL: u64 = 5;
/// The longest `interval`: one day.
pub const MAX_SYNC_INTERVAL: u64 = 24 * 60;
/// Keys of a `[[vaults.sync]]` table that are not module settings.
pub(crate) const SYNC_KEYS: [&str; 5] = ["id", "kind", "mode", "interval", "encrypt"];

/// A `[[vaults.sync]]` table (ADR-031 § 2.1): `settings` are its module's non-secret fields as
/// written (strings, integers, booleans); the module's schema checks them when the target runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncTarget {
    pub id: String,
    pub kind: String,
    pub mode: SyncMode,
    pub interval_minutes: u64,
    /// Files are stored on the remote as `age` ciphertext, `<path>.age` (ADR-031 § 4).
    pub encrypt: bool,
    pub settings: BTreeMap<String, Value>,
}

#[derive(Deserialize)]
struct RawSyncTarget {
    id: String,
    kind: String,
    mode: SyncMode,
    #[serde(default)]
    interval: Option<u64>,
    #[serde(default)]
    encrypt: bool,
    #[serde(flatten)]
    settings: BTreeMap<String, toml::Value>,
}

impl RawSyncTarget {
    fn target(self) -> Result<SyncTarget, String> {
        let id = self.id;
        if !is_valid_id(&id) || !is_valid_id(&self.kind) {
            return Err(format!(
                "sync target \"{id}\": id and kind must use letters, digits, \".\", \"_\" or \"-\""
            ));
        }
        let interval_minutes = self.interval.unwrap_or(DEFAULT_SYNC_INTERVAL);
        if !(1..=MAX_SYNC_INTERVAL).contains(&interval_minutes) {
            return Err(format!(
                "sync target \"{id}\": interval must be 1 to {MAX_SYNC_INTERVAL} minutes"
            ));
        }
        let mut settings = BTreeMap::new();
        for (key, value) in self.settings {
            let value = match value {
                toml::Value::String(s) => Value::String(s),
                toml::Value::Integer(n) => Value::from(n),
                toml::Value::Boolean(b) => Value::Bool(b),
                _ => {
                    return Err(format!(
                        "sync target \"{id}\": {key} must be a string, a number or true/false"
                    ))
                }
            };
            settings.insert(key, value);
        }
        Ok(SyncTarget {
            id,
            kind: self.kind,
            mode: self.mode,
            interval_minutes,
            encrypt: self.encrypt,
            settings,
        })
    }
}

/// B3a: at most one two-way source per vault (Git `sync` or a GitHub vault, or one target with
/// `mode = "sync"`), any number of backups. The error names the source already there.
fn check_two_way(
    git: GitMode,
    remote: Option<&GitRemote>,
    targets: &[SyncTarget],
) -> Result<(), String> {
    let git = match (remote, git) {
        (Some(_), _) => Some("its GitHub repository".to_string()),
        (None, GitMode::Sync) => Some("Git (git = \"sync\")".to_string()),
        _ => None,
    };
    let mut sources = git.into_iter().chain(
        targets
            .iter()
            .filter(|t| t.mode == SyncMode::Sync)
            .map(|t| format!("sync target \"{}\"", t.id)),
    );
    match (sources.next(), sources.next()) {
        (Some(first), Some(second)) => Err(format!(
            "{second} cannot sync two ways: the vault already syncs two ways with {first} (a vault has one two-way source; add it as a backup)"
        )),
        _ => Ok(()),
    }
}

/// The templates folder of a vault without a `templates` key (PRD-049 § 6).
pub const DEFAULT_TEMPLATES: &str = "templates";

impl VaultEntry {
    /// The vault-relative templates folder: `templates` as set, else `templates`, or
    /// `<first content root>/templates` with content roots (inside what the index sees).
    pub fn templates_folder(&self) -> String {
        match (&self.templates, self.content_roots.first()) {
            (Some(folder), _) => folder.clone(),
            (None, Some(root)) => format!("{root}/{DEFAULT_TEMPLATES}"),
            (None, None) => DEFAULT_TEMPLATES.into(),
        }
    }

    /// The days versions are kept, `None` = all: `history_days`, else 30 with Git snapshots or
    /// a GitHub repository, else all (PRD-054 QH5).
    pub fn history_retention(&self) -> Option<u32> {
        match self.history_days {
            Some(0) => None,
            Some(days) => Some(days),
            None if self.git != GitMode::Off || self.remote.is_some() => Some(30),
            None => None,
        }
    }
}

/// `text` with only the `history_days` key of the existing entry `id` set. `None` when there
/// is no such entry.
pub fn with_history_days(text: &str, id: &str, days: u32) -> Result<Option<String>, String> {
    let mut doc = edit(text)?;
    let tables = vault_tables(&mut doc)?;
    let Some(table) = tables
        .iter_mut()
        .find(|t| t.get("id").and_then(|v| v.as_str()) == Some(id))
    else {
        return Ok(None);
    };
    table.insert("history_days", toml_edit::value(i64::from(days)));
    Ok(Some(doc.to_string()))
}

/// A `templates` value: trimmed, trailing `/` dropped; empty = `None` (the default). Refused
/// when absolute (a leading `/` too, never stripped), with `\`, a drive, `..`, an empty or a
/// dot segment (`.obsidian/t`: hidden folders are not indexed), or outside `content_roots`
/// (normalized, ADR-012).
pub(crate) fn normalize_templates(
    raw: &str,
    content_roots: &[String],
) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    let folder = trimmed.trim_end_matches('/');
    // Checked before the trailing `/` goes: `/` or `///` is absolute, not the default.
    let absolute = trimmed.starts_with('/');
    if folder.is_empty() && !absolute {
        return Ok(None);
    }
    let drive = folder.as_bytes().get(1) == Some(&b':');
    if absolute || folder.contains('\\') || folder.contains('\0') || drive {
        return Err(format!(
            "templates folder \"{raw}\" must be a folder inside the vault, not an absolute path"
        ));
    }
    if folder
        .split('/')
        .any(|s| s.is_empty() || s == ".." || s.starts_with('.'))
    {
        return Err(format!(
            "templates folder \"{raw}\" must not hold \"..\", an empty segment or a hidden (dot) folder"
        ));
    }
    if !crate::index::in_content_roots(folder, content_roots) {
        return Err(format!(
            "templates folder \"{raw}\" must sit inside the content roots ({})",
            content_roots.join(", ")
        ));
    }
    Ok(Some(folder.to_string()))
}

/// `remote`, `branch`, `update` and `update_interval` of a GitHub vault's entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitRemote {
    /// Canonical (`github::parse_repo_url`): `git@github.com:o/r.git` or `https://…`.
    pub url: String,
    pub branch: String,
    pub update: UpdateMode,
    pub interval_minutes: u64,
}

impl GitRemote {
    /// Over SSH with the vault's deploy key; else a public `https://` repository.
    pub fn ssh(&self) -> bool {
        !self.url.starts_with("https://")
    }
}

#[derive(Deserialize)]
struct RawConfig {
    #[serde(default)]
    vaults: Vec<RawVault>,
}

/// `[modules]` (ADR-031 § 1): the instance allowlist.
#[derive(Deserialize, Default)]
struct RawModules {
    #[serde(default)]
    enabled: Vec<String>,
}

#[derive(Deserialize)]
struct RawVault {
    id: String,
    #[serde(default)]
    name: Option<String>,
    path: PathBuf,
    #[serde(default)]
    content_roots: Vec<String>,
    #[serde(default)]
    templates: Option<String>,
    #[serde(default)]
    git: GitMode,
    #[serde(default)]
    git_init: bool,
    #[serde(default)]
    remote: Option<String>,
    #[serde(default)]
    branch: Option<String>,
    #[serde(default)]
    update: UpdateMode,
    #[serde(default)]
    update_interval: Option<u64>,
    #[serde(default)]
    modules: Vec<String>,
    #[serde(default)]
    sync: Vec<RawSyncTarget>,
    #[serde(default)]
    history_days: Option<u32>,
}

impl RawVault {
    /// A GitHub vault is an entry with a `branch`. A `remote` alone is a note
    /// (`migrate-from-v1` writes the v1 remote that way) and is ignored, as before.
    fn remote(&self) -> Result<Option<GitRemote>, String> {
        let Some(branch) = &self.branch else {
            return Ok(None);
        };
        let url = self.remote.as_deref().ok_or("a branch needs a remote")?;
        let url = github::parse_repo_url(url)?.url;
        if !github::valid_branch(branch) {
            return Err(format!("branch \"{branch}\" is not a valid branch name"));
        }
        let branch = branch.clone();
        let interval_minutes = self
            .update_interval
            .unwrap_or(github::DEFAULT_INTERVAL_MINUTES);
        if !(1..=github::MAX_INTERVAL_MINUTES).contains(&interval_minutes) {
            return Err(format!(
                "update_interval must be 1 to {} minutes",
                github::MAX_INTERVAL_MINUTES
            ));
        }
        Ok(Some(GitRemote {
            url,
            branch,
            update: self.update,
            interval_minutes,
        }))
    }
}

/// `normalizeContentRoots` of `apps/web/server/vault/content-roots.ts`: trimmed, no outer
/// slashes, no empty / `.` / `..` segments, deduplicated.
pub(crate) fn normalize_content_roots(roots: Vec<String>) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = Vec::new();
    for raw in roots {
        let root = raw.trim().trim_matches('/');
        if root.is_empty() {
            return Err("content root must not be empty".into());
        }
        if root.contains('\\') || root.contains('\0') {
            return Err(format!(
                "content root \"{raw}\" must use forward slashes only"
            ));
        }
        if root
            .split('/')
            .any(|s| s.is_empty() || s == "." || s == "..")
        {
            return Err(format!(
                "content root \"{raw}\" contains invalid path segments"
            ));
        }
        if !out.iter().any(|r| r == root) {
            out.push(root.to_string());
        }
    }
    Ok(out)
}

/// Vault ids appear in URLs and match Node workspace ids.
pub(crate) fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        && id != "."
        && id != ".."
}

/// A vault id as an agent names it: a local one, or a remote server's `<server>~<vault>`
/// (ADR-025 § 2), which a desktop relays (card A10).
pub(crate) fn is_vault_ref(id: &str) -> bool {
    is_valid_id(id)
        || id
            .split_once('~')
            .is_some_and(|(server, vault)| is_valid_id(server) && is_valid_id(vault))
}

/// Parse `fluffmind.toml` text; relative vault paths resolve against `base` (the data dir),
/// so only a `../…` one can pass `check_roots` (no vault inside the data dir).
pub fn parse(text: &str, base: &Path) -> Result<Vec<VaultEntry>, String> {
    let entries = parse_entries(text, base)?;
    if entries.is_empty() {
        return Err(format!("{CONFIG_FILE} lists no [[vaults]]"));
    }
    Ok(entries)
}

/// `parse`, but no `[[vaults]]` is valid: a team instance starts empty and its admin adds
/// the vaults.
pub fn parse_entries(text: &str, base: &Path) -> Result<Vec<VaultEntry>, String> {
    let raw: RawConfig = toml::from_str(text).map_err(|e| format!("{CONFIG_FILE}: {e}"))?;
    let mut entries: Vec<VaultEntry> = Vec::with_capacity(raw.vaults.len());
    for vault in raw.vaults {
        if !is_valid_id(&vault.id) {
            return Err(format!(
                "{CONFIG_FILE}: vault id \"{}\" must use letters, digits, \".\", \"_\" or \"-\"",
                vault.id
            ));
        }
        if entries.iter().any(|e| e.id == vault.id) {
            return Err(format!(
                "{CONFIG_FILE}: duplicate vault id \"{}\"",
                vault.id
            ));
        }
        let remote = vault
            .remote()
            .map_err(|e| format!("{CONFIG_FILE}: vault \"{}\": {e}", vault.id))?;
        let content_roots = normalize_content_roots(vault.content_roots)
            .map_err(|e| format!("{CONFIG_FILE}: vault \"{}\": {e}", vault.id))?;
        let templates = match &vault.templates {
            Some(raw) => normalize_templates(raw, &content_roots)
                .map_err(|e| format!("{CONFIG_FILE}: vault \"{}\": {e}", vault.id))?,
            None => None,
        };
        let in_vault = |e: String| format!("{CONFIG_FILE}: vault \"{}\": {e}", vault.id);
        let mut sync: Vec<SyncTarget> = Vec::with_capacity(vault.sync.len());
        for raw in vault.sync {
            let target = raw.target().map_err(in_vault)?;
            if sync.iter().any(|t| t.id == target.id) {
                return Err(in_vault(format!(
                    "duplicate sync target id \"{}\"",
                    target.id
                )));
            }
            sync.push(target);
        }
        check_two_way(vault.git, remote.as_ref(), &sync).map_err(in_vault)?;
        entries.push(VaultEntry {
            id: vault.id,
            name: vault
                .name
                .map(|n| n.trim().to_string())
                .filter(|n| !n.is_empty()),
            path: base.join(vault.path),
            content_roots,
            templates,
            git: vault.git,
            git_init: vault.git_init,
            remote,
            modules: vault.modules,
            sync,
            history_days: vault.history_days,
        });
    }
    Ok(entries)
}

/// `[modules] enabled` of `<data dir>/fluffmind.toml` (ADR-031 § 1): the modules an admin
/// allowed on this instance, as written (unknown ids kept). No file or no table = none.
pub fn load_modules(data_dir: &Path) -> Result<Vec<String>, String> {
    let Some(text) = read_config(data_dir)? else {
        return Ok(Vec::new());
    };
    modules_of(&text)
}

pub(crate) fn modules_of(text: &str) -> Result<Vec<String>, String> {
    #[derive(Deserialize)]
    struct File {
        #[serde(default)]
        modules: RawModules,
    }
    let raw: File = toml::from_str(text).map_err(|e| format!("{CONFIG_FILE}: {e}"))?;
    Ok(raw.modules.enabled)
}

/// `[sync] allowed_origins` of `<data dir>/fluffmind.toml` (ADR-031 § 3): internal origins an
/// admin lets a team target name, as `scheme://host[:port]` (an entry that is no URL is left out).
/// Read on each use, so a hand edit applies without a restart.
pub fn load_sync_origins(data_dir: &Path) -> Result<Vec<String>, String> {
    #[derive(Deserialize, Default)]
    struct RawSync {
        #[serde(default)]
        allowed_origins: Vec<String>,
    }
    #[derive(Deserialize)]
    struct File {
        #[serde(default)]
        sync: RawSync,
    }
    let Some(text) = read_config(data_dir)? else {
        return Ok(Vec::new());
    };
    let raw: File = toml::from_str(&text).map_err(|e| format!("{CONFIG_FILE}: {e}"))?;
    Ok(raw
        .sync
        .allowed_origins
        .iter()
        .filter_map(|o| reqwest::Url::parse(o.trim()).ok())
        .map(|u| u.origin().ascii_serialization())
        .filter(|o| o != "null")
        .collect())
}

/// `list` with `id` added (at the end) or removed; every other value and its formatting kept.
fn switch_in(list: &mut toml_edit::Array, id: &str, on: bool) {
    let present = list.iter().any(|v| v.as_str() == Some(id));
    if on && !present {
        list.push(id);
    } else if !on {
        list.retain(|v| v.as_str() != Some(id));
    }
}

/// `text` with `id` added to or removed from `[modules] enabled` (the table is created at the
/// end when missing); everything else, comments too, is kept.
pub fn with_instance_module(text: &str, id: &str, on: bool) -> Result<String, String> {
    let mut doc = edit(text)?;
    let table = doc
        .entry("modules")
        .or_insert(toml_edit::table())
        .as_table_like_mut()
        .ok_or_else(|| format!("{CONFIG_FILE}: modules must be a table"))?;
    let list = table
        .entry("enabled")
        .or_insert(toml_edit::value(toml_edit::Array::new()))
        .as_array_mut()
        .ok_or_else(|| format!("{CONFIG_FILE}: [modules] enabled must be a list"))?;
    switch_in(list, id, on);
    Ok(doc.to_string())
}

/// `text` with `id` added to or removed from the `modules` of the existing entry `vault`
/// (an empty list removes the key); everything else is kept. `None` when there is no entry.
pub fn with_vault_module(
    text: &str,
    vault: &str,
    id: &str,
    on: bool,
) -> Result<Option<String>, String> {
    let mut doc = edit(text)?;
    let tables = vault_tables(&mut doc)?;
    let Some(table) = tables
        .iter_mut()
        .find(|t| t.get("id").and_then(|v| v.as_str()) == Some(vault))
    else {
        return Ok(None);
    };
    let list = table
        .entry("modules")
        .or_insert(toml_edit::value(toml_edit::Array::new()))
        .as_array_mut()
        .ok_or_else(|| format!("{CONFIG_FILE}: vault \"{vault}\": modules must be a list"))?;
    switch_in(list, id, on);
    if list.is_empty() {
        table.remove("modules");
    }
    Ok(Some(doc.to_string()))
}

/// `text` with the sync target `target.id` of the existing entry `vault` added (at the end) or
/// replaced in place: its keys rewritten, its comments kept. `None` when there is no entry.
pub fn with_sync_target(
    text: &str,
    vault: &str,
    target: &SyncTarget,
) -> Result<Option<String>, String> {
    let mut doc = edit(text)?;
    let tables = vault_tables(&mut doc)?;
    let Some(entry) = tables
        .iter_mut()
        .find(|t| t.get("id").and_then(|v| v.as_str()) == Some(vault))
    else {
        return Ok(None);
    };
    let list = entry
        .entry("sync")
        .or_insert(toml_edit::Item::ArrayOfTables(Default::default()))
        .as_array_of_tables_mut()
        .ok_or_else(|| format!("{CONFIG_FILE}: vault \"{vault}\": sync must be [[vaults.sync]]"))?;
    let index = list
        .iter()
        .position(|t| t.get("id").and_then(|v| v.as_str()) == Some(target.id.as_str()));
    let table = match index {
        Some(i) => list.get_mut(i).expect("position is in range"),
        None => {
            list.push(toml_edit::Table::new());
            list.get_mut(list.len() - 1).expect("just pushed")
        }
    };
    let keep: Vec<String> = table
        .iter()
        .map(|(key, _)| key.to_string())
        .filter(|key| !SYNC_KEYS.contains(&key.as_str()) && !target.settings.contains_key(key))
        .collect();
    for key in keep {
        table.remove(&key);
    }
    // A value written as it already is keeps its line's comment.
    let set = |table: &mut toml_edit::Table, key: &str, value: toml_edit::Value| {
        use toml_edit::Value as V;
        let same = match (table.get(key).and_then(toml_edit::Item::as_value), &value) {
            (Some(V::String(a)), V::String(b)) => a.value() == b.value(),
            (Some(V::Integer(a)), V::Integer(b)) => a.value() == b.value(),
            (Some(V::Boolean(a)), V::Boolean(b)) => a.value() == b.value(),
            _ => false,
        };
        if !same {
            table.insert(key, toml_edit::Item::Value(value));
        }
    };
    set(table, "id", target.id.as_str().into());
    set(table, "kind", target.kind.as_str().into());
    set(table, "mode", target.mode.name().into());
    if target.interval_minutes == DEFAULT_SYNC_INTERVAL {
        table.remove("interval");
    } else {
        set(table, "interval", (target.interval_minutes as i64).into());
    }
    if target.encrypt {
        set(table, "encrypt", true.into());
    } else {
        table.remove("encrypt");
    }
    for (key, value) in &target.settings {
        let value: toml_edit::Value = match value {
            Value::Bool(b) => (*b).into(),
            Value::Number(n) => n.as_i64().ok_or("settings hold integers")?.into(),
            Value::String(s) => s.as_str().into(),
            _ => return Err(format!("{key} must be a string, a number or true/false")),
        };
        set(table, key, value);
    }
    Ok(Some(doc.to_string()))
}

/// `text` without the sync target `id` of the entry `vault`; `None` when either is missing.
pub fn without_sync_target(text: &str, vault: &str, id: &str) -> Result<Option<String>, String> {
    let mut doc = edit(text)?;
    let tables = vault_tables(&mut doc)?;
    let Some(entry) = tables
        .iter_mut()
        .find(|t| t.get("id").and_then(|v| v.as_str()) == Some(vault))
    else {
        return Ok(None);
    };
    let Some(list) = entry
        .get_mut("sync")
        .and_then(toml_edit::Item::as_array_of_tables_mut)
    else {
        return Ok(None);
    };
    let Some(index) = list
        .iter()
        .position(|t| t.get("id").and_then(|v| v.as_str()) == Some(id))
    else {
        return Ok(None);
    };
    list.remove(index);
    if list.is_empty() {
        entry.remove("sync");
    }
    Ok(Some(doc.to_string()))
}

/// The vaults of a team instance: those of `fluffmind.toml`, none without one.
pub fn load_entries(data_dir: &Path) -> Result<Vec<VaultEntry>, String> {
    match read_config(data_dir)? {
        Some(text) => parse_entries(&text, data_dir),
        None => Ok(Vec::new()),
    }
}

/// `--vault` (snapshot mode `git`, no `git_init`) wins over the config file.
pub fn load(
    data_dir: &Path,
    vault: Option<&Path>,
    git: GitMode,
) -> Result<Vec<VaultEntry>, String> {
    if let Some(vault) = vault {
        return Ok(vec![VaultEntry {
            id: DEFAULT_VAULT_ID.into(),
            path: std::path::absolute(vault).map_err(|e| e.to_string())?,
            git,
            ..Default::default()
        }]);
    }
    let file = data_dir.join(CONFIG_FILE);
    match std::fs::read_to_string(&file) {
        Ok(text) => parse(&text, data_dir),
        Err(e) if e.kind() == ErrorKind::NotFound => Err(format!(
            "No vaults: pass --vault <path> or create {}",
            file.display()
        )),
        Err(e) => Err(format!("{}: {e}", file.display())),
    }
}

#[derive(Deserialize)]
struct RawAuthFile {
    #[serde(default)]
    auth: RawAuth,
}

#[derive(Deserialize, Default)]
struct RawAuth {
    mode: Option<String>,
    hash: Option<String>,
    pin_length: Option<usize>,
}

fn read_config(data_dir: &Path) -> Result<Option<String>, String> {
    let file = data_dir.join(CONFIG_FILE);
    match std::fs::read_to_string(&file) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", file.display())),
    }
}

/// The auth mode of an instance: `[auth] mode` in `fluffmind.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Auth {
    /// `none`: no login (loopback only unless a token or `FLUFFMIND_ALLOW_OPEN=1`).
    Open,
    /// `pin` / `password`: one owner (R4b).
    Solo(Lock),
    /// `users`: accounts, teams and per-vault grants in `fluffmind.db` (R5a).
    Users,
}

/// The `[auth]` table of `<data dir>/fluffmind.toml`, read even with `--vault`: the lock
/// belongs to the instance, not to a vault. No file, no table or mode `none` = open.
pub fn load_auth(data_dir: &Path) -> Result<Auth, String> {
    let Some(text) = read_config(data_dir)? else {
        return Ok(Auth::Open);
    };
    let raw: RawAuthFile = toml::from_str(&text).map_err(|e| format!("{CONFIG_FILE}: {e}"))?;
    let secret = match raw.auth.mode.as_deref() {
        None | Some("none") => return Ok(Auth::Open),
        Some("users") => return Ok(Auth::Users),
        Some("pin") => Secret::Pin,
        Some("password") => Secret::Password,
        Some(other) => {
            return Err(format!(
                "{CONFIG_FILE}: [auth] mode \"{other}\" must be \"none\", \"pin\", \"password\" or \"users\""
            ))
        }
    };
    let name = secret.name();
    let hash = raw.auth.hash.ok_or_else(|| {
        format!("{CONFIG_FILE}: [auth] mode \"{name}\" needs a hash: run `fluffmind set-{name}`")
    })?;
    check_hash(&hash).map_err(|e| format!("{CONFIG_FILE}: {e}"))?;
    // A hand-edited length the lock page cannot show counts as none (6 fields).
    let pin_length = raw
        .auth
        .pin_length
        .filter(|n| secret == Secret::Pin && (6..=MAX_PIN_FIELDS).contains(n));
    Ok(Auth::Solo(Lock {
        secret,
        hash,
        pin_length,
    }))
}

/// The solo lock of `fluffmind.toml`, if its mode is `pin` or `password`.
pub fn load_lock(data_dir: &Path) -> Result<Option<Lock>, String> {
    Ok(match load_auth(data_dir)? {
        Auth::Solo(lock) => Some(lock),
        Auth::Open | Auth::Users => None,
    })
}

#[derive(Deserialize)]
struct RawForwardFile {
    forward_auth: Option<RawForwardAuth>,
}

#[derive(Deserialize)]
struct RawForwardAuth {
    header: String,
    trusted_proxies: Vec<String>,
    #[serde(default)]
    auto_create: bool,
}

/// The `[forward_auth]` table of `<data dir>/fluffmind.toml`, if any (`forward.rs`).
pub fn load_forward_auth(data_dir: &Path) -> Result<Option<ForwardAuth>, String> {
    let Some(text) = read_config(data_dir)? else {
        return Ok(None);
    };
    let raw: RawForwardFile = toml::from_str(&text).map_err(|e| format!("{CONFIG_FILE}: {e}"))?;
    raw.forward_auth
        .map(|f| ForwardAuth::new(&f.header, &f.trusted_proxies, f.auto_create))
        .transpose()
        .map_err(|e| format!("{CONFIG_FILE}: {e}"))
}

fn edit(text: &str) -> Result<toml_edit::DocumentMut, String> {
    text.parse().map_err(|e| format!("{CONFIG_FILE}: {e}"))
}

/// `text` with `[auth] mode` (and `hash`, or none) set, `pin_length` removed; everything
/// else (comments too) is kept.
pub(crate) fn with_auth(text: &str, mode: &str, hash: Option<&str>) -> Result<String, String> {
    with_lock(text, mode, hash, None)
}

fn with_lock(
    text: &str,
    mode: &str,
    hash: Option<&str>,
    pin_length: Option<usize>,
) -> Result<String, String> {
    let mut doc = edit(text)?;
    let auth = doc
        .entry("auth")
        .or_insert(toml_edit::table())
        .as_table_like_mut()
        .ok_or_else(|| format!("{CONFIG_FILE}: auth must be a table"))?;
    auth.insert("mode", toml_edit::value(mode));
    match hash {
        Some(hash) => auth.insert("hash", toml_edit::value(hash)),
        None => auth.remove("hash"),
    };
    match pin_length {
        Some(n) => auth.insert("pin_length", toml_edit::value(n as i64)),
        None => auth.remove("pin_length"),
    };
    Ok(doc.to_string())
}

/// Replaces `<data dir>/fluffmind.toml` with `text`; returns its path. The file and the data
/// dir end up owner-only: the hash of a 6-digit PIN is cracked offline in seconds by anyone
/// who can read it.
pub fn save_config(data_dir: &Path, text: &str) -> Result<PathBuf, String> {
    let file = data_dir.join(CONFIG_FILE);
    crate::fsio::write_private(&file, text.as_bytes())
        .map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(file)
}

/// The current text of `<data dir>/fluffmind.toml`, empty when there is none.
pub fn config_text(data_dir: &Path) -> Result<String, String> {
    Ok(read_config(data_dir)?.unwrap_or_default())
}

/// Writes the lock into `<data dir>/fluffmind.toml` (created if missing); returns its path.
pub async fn save_lock(data_dir: &Path, lock: &Lock) -> Result<PathBuf, String> {
    save_lock_now(data_dir, lock)
}

/// `save_lock` for a caller holding a lock guard (`AppState::config_edit`).
pub(crate) fn save_lock_now(data_dir: &Path, lock: &Lock) -> Result<PathBuf, String> {
    let text = with_lock(
        &config_text(data_dir)?,
        lock.secret.name(),
        Some(&lock.hash),
        lock.pin_length,
    )?;
    save_config(data_dir, &text)
}

/// The auth mode `serve` starts with: the one in `fluffmind.toml`, else, on a first start
/// (for a container with no shell), `FLUFFMIND_ADMIN_PASSWORD` alone is saved as a password
/// lock, and with `FLUFFMIND_ADMIN_EMAIL` it switches the instance to mode `users` (the
/// first admin is created by `team::bootstrap_admin`). Once a mode is saved both variables
/// are ignored here.
pub async fn start_auth(
    data_dir: &Path,
    admin_password: Option<&str>,
    admin_email: Option<&str>,
) -> Result<Auth, String> {
    let auth = load_auth(data_dir)?;
    if auth != Auth::Open {
        return Ok(auth);
    }
    let Some(password) = admin_password.filter(|p| !p.is_empty()) else {
        return Ok(Auth::Open);
    };
    if admin_email.is_some_and(|e| !e.trim().is_empty()) {
        // The password is checked when the admin is created.
        let text = with_auth(&config_text(data_dir)?, "users", None)?;
        let file = save_config(data_dir, &text)?;
        println!(
            "FLUFFMIND_ADMIN_EMAIL set auth mode \"users\" in {}",
            file.display()
        );
        return Ok(Auth::Users);
    }
    let lock = Lock::new(Secret::Password, password)
        .map_err(|e| format!("FLUFFMIND_ADMIN_PASSWORD: {e}"))?;
    let file = save_lock(data_dir, &lock).await?;
    println!(
        "FLUFFMIND_ADMIN_PASSWORD set the master password in {}",
        file.display()
    );
    Ok(Auth::Solo(lock))
}

/// A `[[vaults]]` entry as an admin sends it (`path` as typed: a relative one resolves
/// against the data dir, and must lead out of it to pass `check_roots`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RawEntry {
    pub id: String,
    /// Display name; `None` keeps the entry's current one (or none).
    pub name: Option<String>,
    pub path: String,
    pub content_roots: Vec<String>,
    /// Templates folder as typed; `None` keeps the entry's current one (or none), `Some("")`
    /// removes it (the default). `parse_entries` checks it.
    pub templates: Option<String>,
    pub git: GitMode,
    pub git_init: bool,
}

fn vault_tables(doc: &mut toml_edit::DocumentMut) -> Result<&mut toml_edit::ArrayOfTables, String> {
    doc.entry("vaults")
        .or_insert(toml_edit::Item::ArrayOfTables(Default::default()))
        .as_array_of_tables_mut()
        .ok_or_else(|| format!("{CONFIG_FILE}: vaults must be [[vaults]] tables: edit it by hand"))
}

/// The id among `ids` that differs from `id` only by case: on a case-insensitive filesystem
/// (macOS, Windows) both would share one deploy key folder (`keys/<id>/`).
pub fn case_twin<'a>(ids: impl IntoIterator<Item = &'a str>, id: &str) -> Option<String> {
    ids.into_iter()
        .find(|other| *other != id && other.eq_ignore_ascii_case(id))
        .map(str::to_string)
}

/// `text` with the entry `raw.id` added, or changed in place (its comments and unknown keys
/// stay); every other line is kept. Default values are left out of the file.
pub fn with_vault(text: &str, raw: &RawEntry) -> Result<String, String> {
    let mut doc = edit(text)?;
    let tables = vault_tables(&mut doc)?;
    let index = tables
        .iter()
        .position(|t| t.get("id").and_then(|v| v.as_str()) == Some(raw.id.as_str()));
    let table = match index {
        Some(i) => tables.get_mut(i).expect("position is in range"),
        None => {
            if let Some(twin) =
                case_twin(tables.iter().filter_map(|t| t.get("id")?.as_str()), &raw.id)
            {
                return Err(format!(
                    "Vault id \"{}\" differs from \"{twin}\" only by case: choose another id",
                    raw.id
                ));
            }
            let mut table = toml_edit::Table::new();
            table.insert("id", toml_edit::value(raw.id.as_str()));
            tables.push(table);
            tables.get_mut(tables.len() - 1).expect("just pushed")
        }
    };
    if let Some(name) = &raw.name {
        table.insert("name", toml_edit::value(name.as_str()));
    }
    table.insert("path", toml_edit::value(raw.path.as_str()));
    if raw.content_roots.is_empty() {
        table.remove("content_roots");
    } else {
        let roots: toml_edit::Array = raw.content_roots.iter().map(String::as_str).collect();
        table.insert("content_roots", toml_edit::value(roots));
    }
    if let Some(templates) = &raw.templates {
        set_templates(table, templates);
    }
    match raw.git {
        GitMode::Off => table.remove("git"),
        GitMode::Commit => table.insert("git", toml_edit::value("commit")),
        GitMode::Sync => table.insert("git", toml_edit::value("sync")),
    };
    if raw.git_init {
        table.insert("git_init", toml_edit::value(true));
    } else {
        table.remove("git_init");
    }
    mark_vaults_configured(&mut doc)?;
    Ok(doc.to_string())
}

/// `templates` of one entry: trimmed and without a trailing `/`; empty removes the key. Only
/// slashes (`/`, `///`) are written as they are, so `normalize_templates` refuses them.
fn set_templates(table: &mut toml_edit::Table, templates: &str) {
    let trimmed = templates.trim();
    let folder = match trimmed.trim_end_matches('/') {
        "" => trimmed,
        folder => folder,
    };
    if folder.is_empty() {
        table.remove("templates");
    } else {
        table.insert("templates", toml_edit::value(folder));
    }
}

/// `text` with only the `templates` key of the existing entry `id` changed (empty = removed,
/// the default); everything else, comments too, is kept. `None` when there is no such entry.
pub fn with_templates(text: &str, id: &str, templates: &str) -> Result<Option<String>, String> {
    let mut doc = edit(text)?;
    let tables = vault_tables(&mut doc)?;
    let Some(table) = tables
        .iter_mut()
        .find(|t| t.get("id").and_then(|v| v.as_str()) == Some(id))
    else {
        return Ok(None);
    };
    set_templates(table, templates);
    Ok(Some(doc.to_string()))
}

/// `text` without the entry `id` (`None` when there is no such entry). The folder stays.
pub fn without_vault(text: &str, id: &str) -> Result<Option<String>, String> {
    let mut doc = edit(text)?;
    let tables = vault_tables(&mut doc)?;
    let Some(index) = tables
        .iter()
        .position(|t| t.get("id").and_then(|v| v.as_str()) == Some(id))
    else {
        return Ok(None);
    };
    tables.remove(index);
    mark_vaults_configured(&mut doc)?;
    Ok(Some(doc.to_string()))
}

/// `text` with the GitHub keys of the existing entry `id` set (defaults left out); `with_vault`
/// never touches them, so a later edit of the entry keeps its remote.
pub fn with_remote(text: &str, id: &str, remote: &GitRemote) -> Result<String, String> {
    let mut doc = edit(text)?;
    let tables = vault_tables(&mut doc)?;
    let table = tables
        .iter_mut()
        .find(|t| t.get("id").and_then(|v| v.as_str()) == Some(id))
        .ok_or_else(|| format!("{CONFIG_FILE}: no vault \"{id}\""))?;
    table.insert("remote", toml_edit::value(remote.url.as_str()));
    table.insert("branch", toml_edit::value(remote.branch.as_str()));
    match remote.update {
        UpdateMode::Auto => table.remove("update"),
        UpdateMode::Notify => table.insert("update", toml_edit::value("notify")),
    };
    if remote.interval_minutes == github::DEFAULT_INTERVAL_MINUTES {
        table.remove("update_interval");
    } else {
        table.insert(
            "update_interval",
            toml_edit::value(remote.interval_minutes as i64),
        );
    }
    Ok(doc.to_string())
}

/// The entries of `text` as written (paths unresolved), for the admin API.
pub fn raw_entries(text: &str) -> Result<Vec<RawEntry>, String> {
    let raw: RawConfig = toml::from_str(text).map_err(|e| format!("{CONFIG_FILE}: {e}"))?;
    Ok(raw
        .vaults
        .into_iter()
        .map(|v| RawEntry {
            id: v.id,
            name: v.name,
            path: v.path.to_string_lossy().into_owned(),
            content_roots: v.content_roots,
            templates: v.templates,
            git: v.git,
            git_init: v.git_init,
        })
        .collect())
}

fn vaults_configured(doc: &toml_edit::DocumentMut) -> bool {
    doc.get(SETUP_TABLE)
        .and_then(|setup| setup.get(DEFAULT_VAULT_KEY))
        .and_then(|v| v.as_bool())
        == Some(false)
}

/// Every vault edit sets `[setup] default_vault = false` (a new table goes at the end, so
/// the file's comments stay put): removing every vault never brings the default one back.
fn mark_vaults_configured(doc: &mut toml_edit::DocumentMut) -> Result<(), String> {
    if vaults_configured(doc) {
        return Ok(());
    }
    doc.entry(SETUP_TABLE)
        .or_insert(toml_edit::table())
        .as_table_like_mut()
        .ok_or_else(|| format!("{CONFIG_FILE}: setup must be a table"))?
        .insert(DEFAULT_VAULT_KEY, toml_edit::value(false));
    Ok(())
}

/// The Android app's exception to "a new module is off" (ADR-031 § 1.2 as amended, PRD-055 O3):
/// once per data dir, allows the sync modules `webdav` and `s3` on the instance. An existing
/// `[modules]` table is a choice already made and stays; vault switches are never touched.
pub fn ensure_default_modules(data_dir: &Path) -> Result<(), String> {
    let mut text = config_text(data_dir)?;
    let doc = edit(&text)?;
    let done = doc
        .get(SETUP_TABLE)
        .and_then(|setup| setup.get(DEFAULT_MODULES_KEY))
        .and_then(|v| v.as_bool())
        == Some(false);
    if done {
        return Ok(());
    }
    if doc.get("modules").is_none() {
        for module in [&crate::sync::webdav::MODULE, &crate::sync::s3::MODULE] {
            text = with_instance_module(&text, module.id, true)?;
        }
    }
    let mut doc = edit(&text)?;
    doc.entry(SETUP_TABLE)
        .or_insert(toml_edit::table())
        .as_table_like_mut()
        .ok_or_else(|| format!("{CONFIG_FILE}: setup must be a table"))?
        .insert(DEFAULT_MODULES_KEY, toml_edit::value(false));
    save_config(data_dir, &doc.to_string())?;
    Ok(())
}

/// The image's notes volume: when it exists, the implicit default vault goes there.
pub const CONTAINER_VAULTS: &str = "/vaults";

/// Where the default vault goes, and whether the operator chose it: `FLUFFMIND_DEFAULT_VAULT`
/// when set (explicit; empty: no default vault), else `<container>/notes` when `container`
/// (`/vaults`, the image's volume) is a folder, else `~/Documents/FluffMind/notes`, or
/// `~/FluffMind/notes` without a Documents folder.
pub fn default_vault_path(
    env: Option<OsString>,
    container: &Path,
    home: Option<&Path>,
) -> Option<(PathBuf, bool)> {
    if let Some(path) = env {
        return (!path.is_empty()).then(|| (PathBuf::from(path), true));
    }
    if container.is_dir() {
        return Some((container.join(FIRST_VAULT_ID), false));
    }
    let home = home?;
    let documents = home.join("Documents");
    let parent = if documents.is_dir() {
        documents
    } else {
        home.to_path_buf()
    };
    Some((parent.join("FluffMind").join(FIRST_VAULT_ID), false))
}

/// On a data dir that never had a vault (no `[[vaults]]` and no `default_vault = false`),
/// adds vault `notes` at `path` as the admin API would: absolute real path, `check_roots`,
/// folder created, `fluffmind.toml` written (comments kept). Returns the folder it added.
/// `serve` refuses to start on an error with an explicit `FLUFFMIND_DEFAULT_VAULT`, and only
/// warns with an implicit path (a root-owned `/vaults` bind mount must not stop the server).
pub fn ensure_default_vault(
    data_dir: &Path,
    path: Option<&Path>,
) -> Result<Option<PathBuf>, String> {
    let text = config_text(data_dir)?;
    if vaults_configured(&edit(&text)?) || !parse_entries(&text, data_dir)?.is_empty() {
        return Ok(None);
    }
    let Some(path) = path else {
        return Ok(None);
    };
    let refused = |e: String| {
        format!("Cannot create the default vault at {}: {e}. Set FLUFFMIND_DEFAULT_VAULT to another folder, or to an empty value to start without it.", path.display())
    };
    let root = canonical_root(path).map_err(refused)?;
    let raw = RawEntry {
        id: FIRST_VAULT_ID.into(),
        path: root.display().to_string(),
        ..Default::default()
    };
    let text = with_vault(&text, &raw)?;
    check_roots(&parse_entries(&text, data_dir)?, Some(data_dir)).map_err(refused)?;
    std::fs::create_dir_all(&root).map_err(|e| refused(e.to_string()))?;
    save_config(data_dir, &text)?;
    Ok(Some(root))
}

/// The real path of `path` (symlinks and `..` resolved). A missing tail (a folder an admin
/// is adding) is appended to its deepest existing ancestor; it may not contain `..`.
pub fn canonical_root(path: &Path) -> Result<PathBuf, String> {
    let absolute = std::path::absolute(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut existing = absolute.as_path();
    let mut tail = Vec::new();
    loop {
        if let Ok(mut real) = std::fs::canonicalize(existing) {
            real.extend(tail.iter().rev());
            return Ok(real);
        }
        let cannot = || format!("{}: cannot resolve this path", path.display());
        tail.push(existing.file_name().ok_or_else(cannot)?.to_owned());
        existing = existing.parent().ok_or_else(cannot)?;
    }
}

/// Folders no vault may be or sit in: a write-role member could otherwise read or delete
/// system files (a recursive folder delete).
const SYSTEM_DIRS: [&str; 17] = [
    "/bin",
    "/boot",
    "/dev",
    "/etc",
    "/lib",
    "/lib32",
    "/lib64",
    "/proc",
    "/root",
    "/run",
    "/sbin",
    "/sys",
    "/usr",
    "/private/etc",
    "/System",
    "/Library",
    "C:\\Windows",
];

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .and_then(|home| std::fs::canonicalize(home).ok())
}

/// Refuses vault roots that would hand out more than a folder of notes: the filesystem
/// root, the home folder or one of its parents, the data dir (`fluffmind.toml`, the
/// sessions), one of its parents or a folder inside it, a system folder, and two vaults
/// where one contains the other (a grant on one would open the other). Checked on the real
/// paths, at start and on every admin edit.
pub fn check_roots(entries: &[VaultEntry], data_dir: Option<&Path>) -> Result<(), String> {
    let home = home_dir();
    let data = data_dir.map(canonical_root).transpose()?;
    let system: Vec<PathBuf> = SYSTEM_DIRS
        .iter()
        .flat_map(|d| {
            [
                PathBuf::from(d),
                std::fs::canonicalize(d).unwrap_or_default(),
            ]
        })
        .filter(|d| d.parent().is_some())
        .collect();
    let mut roots: Vec<(&str, PathBuf)> = Vec::with_capacity(entries.len());
    for entry in entries {
        let root =
            canonical_root(&entry.path).map_err(|e| format!("vault \"{}\": {e}", entry.id))?;
        let why = if root.parent().is_none() {
            Some("it is the filesystem root".to_string())
        } else if home.as_ref().is_some_and(|home| home.starts_with(&root)) {
            Some("it is the home folder or one of its parents".into())
        } else if data.as_ref().is_some_and(|data| data.starts_with(&root)) {
            Some("it is the data dir or one of its parents".into())
        } else if data.as_ref().is_some_and(|data| root.starts_with(data)) {
            // Before R5a a relative `path` (`notes`) put the vault inside the data dir.
            Some("it sits inside the data dir. Move the folder out of the data dir and set `path` in fluffmind.toml to its new place (an absolute path)".into())
        } else if system.iter().any(|dir| root.starts_with(dir)) {
            Some("it is a system folder".into())
        } else {
            roots
                .iter()
                .find(|(_, other)| other.starts_with(&root) || root.starts_with(other))
                .map(|(id, _)| format!("it contains or sits inside vault \"{id}\""))
        };
        if let Some(why) = why {
            return Err(format!(
                "vault \"{}\" cannot use {}: {why}",
                entry.id,
                root.display()
            ));
        }
        roots.push((&entry.id, root));
    }
    Ok(())
}

/// `localhost`, `127.0.0.0/8` or `::1` (the bind check and the `Host` guard share it).
pub fn is_loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// A non-loopback bind needs a password lock (owner decision 5: never a PIN), or, without
/// a lock (auth mode `none`), a token or `allow_open` (`FLUFFMIND_ALLOW_OPEN=1`): the Node
/// server's S0 rule.
pub fn check_bind(
    host: &str,
    token: Option<&str>,
    allow_open: bool,
    lock: Option<Secret>,
) -> Result<(), String> {
    if is_loopback(host) {
        return Ok(());
    }
    match lock {
        Some(Secret::Pin) => Err([
            format!("[fluffmind] Refusing to start: a PIN only locks a loopback instance, and this binds {host}."),
            "A LAN or VPS bind needs a password: run `fluffmind set-password` (it replaces the PIN), or listen on loopback only (--host 127.0.0.1).".into(),
        ]
        .join("\n")),
        Some(Secret::Password) => Ok(()),
        None if token.is_none() && !allow_open => Err([
            format!("[fluffmind] Refusing to start: authentication is off and it binds a non-loopback host ({host}), so anyone who reaches this server can read and write the vault."),
            "Lock it with a password (`fluffmind set-password`, or FLUFFMIND_ADMIN_PASSWORD on a container's first start), or listen on loopback only (--host 127.0.0.1). To run an open instance on purpose, set FLUFFMIND_ALLOW_OPEN=1.".into(),
            "Behind the Node server (FLUFFMIND_CORE_URL), set FLUFFMIND_CORE_TOKEN instead.".into(),
        ]
        .join("\n")),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_names_a_local_or_a_remote_vault() {
        for id in ["notes", "dedibox~notes", "a.b~c-d"] {
            assert!(is_vault_ref(id), "{id}");
        }
        for id in [
            "", "~notes", "srv~", "a~b~c", "srv~..", "srv~a/b", "srv%7Ea",
        ] {
            assert!(!is_vault_ref(id), "{id}");
        }
    }

    #[test]
    fn parses_vaults_and_resolves_relative_paths() {
        let entries = parse(
            "[[vaults]]\nid = \"a\"\npath = \"/srv/a\"\nname = \"A\"\ncontent_roots = [\" /foam/ \", \"docs/x\", \"foam\"]\ngit = \"sync\"\ngit_init = true\n\n[[vaults]]\nid = \"b\"\npath = \"b\"\n",
            Path::new("/data"),
        )
        .unwrap();
        assert_eq!(
            entries,
            vec![
                VaultEntry {
                    id: "a".into(),
                    name: Some("A".into()),
                    path: "/srv/a".into(),
                    content_roots: vec!["foam".into(), "docs/x".into()],
                    templates: None,
                    git: GitMode::Sync,
                    git_init: true,
                    remote: None,
                    modules: vec![],
                    sync: vec![],
                    history_days: None,
                },
                VaultEntry {
                    id: "b".into(),
                    path: "/data/b".into(),
                    ..Default::default()
                },
            ]
        );
        let bad = "[[vaults]]\nid = \"a\"\npath = \"p\"\ngit = \"live\"\n";
        assert!(parse(bad, Path::new("/data")).is_err());
    }

    #[test]
    fn github_keys_round_trip_and_survive_entry_edits() {
        let base = Path::new("/data");
        let text = with_vault(
            "",
            &RawEntry {
                id: "gh".into(),
                path: "/srv/gh".into(),
                git: GitMode::Sync,
                ..Default::default()
            },
        )
        .unwrap();
        let remote = GitRemote {
            url: "git@github.com:o/r.git".into(),
            branch: "main".into(),
            update: UpdateMode::Notify,
            interval_minutes: 15,
        };
        let text = with_remote(&text, "gh", &remote).unwrap();
        assert_eq!(
            parse(&text, base).unwrap()[0].remote.as_ref(),
            Some(&remote)
        );
        // A later edit of the entry (rename) keeps the remote.
        let renamed = with_vault(
            &text,
            &RawEntry {
                id: "gh".into(),
                name: Some("Notes".into()),
                path: "/srv/gh".into(),
                git: GitMode::Sync,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            parse(&renamed, base).unwrap()[0].remote.as_ref(),
            Some(&remote)
        );
        // Defaults stay out of the file.
        let auto = GitRemote {
            update: UpdateMode::Auto,
            interval_minutes: github::DEFAULT_INTERVAL_MINUTES,
            ..remote
        };
        let text = with_remote(&text, "gh", &auto).unwrap();
        assert!(!text.contains("update"), "{text}");
        assert!(with_remote(&text, "missing", &auto).is_err());
        // A `remote` alone (migrate-from-v1's note, any host) is no GitHub vault.
        let migrated =
            "[[vaults]]\nid = \"a\"\npath = \"/srv/a\"\nremote = \"https://git.example/r.git\"\n";
        assert_eq!(parse(migrated, base).unwrap()[0].remote, None);
        for bad in [
            "remote = \"file:///srv/r.git\"\nbranch = \"main\"",
            "branch = \"main\"",
            "remote = \"git@github.com:o/r.git\"\nbranch = \"-x\"",
            "remote = \"git@github.com:o/r.git\"\nbranch = \"main\"\nupdate_interval = 0",
            "remote = \"git@github.com:o/r.git\"\nbranch = \"main\"\nupdate = \"live\"",
        ] {
            let text = format!("[[vaults]]\nid = \"a\"\npath = \"/srv/a\"\n{bad}\n");
            assert!(parse(&text, base).is_err(), "{bad}");
        }
    }

    #[test]
    fn module_switches_round_trip_and_keep_comments() {
        let base = Path::new("/data");
        let text =
            "# mine\n[[vaults]]\nid = \"a\" # main\npath = \"/srv/a\"\nmodules = [\"gone\"]\n";
        assert_eq!(modules_of(text).unwrap(), Vec::<String>::new());
        // The instance list is created, appended to, and keeps unknown ids.
        let on = with_instance_module(text, "test", true).unwrap();
        let on = with_instance_module(&on, "other", true).unwrap();
        let on = with_instance_module(&on, "test", true).unwrap();
        assert!(on.starts_with("# mine\n") && on.contains("# main"), "{on}");
        assert_eq!(modules_of(&on).unwrap(), ["test", "other"]);
        let off = with_instance_module(&on, "test", false).unwrap();
        assert_eq!(modules_of(&off).unwrap(), ["other"]);
        // A vault switch keeps the unknown id it had; an empty list goes.
        let vault = with_vault_module(&off, "a", "test", true).unwrap().unwrap();
        assert!(vault.contains("# main"), "{vault}");
        assert_eq!(parse(&vault, base).unwrap()[0].modules, ["gone", "test"]);
        let vault = with_vault_module(&vault, "a", "gone", false)
            .unwrap()
            .unwrap();
        let vault = with_vault_module(&vault, "a", "test", false)
            .unwrap()
            .unwrap();
        assert!(!vault.contains("modules = ["), "{vault}");
        assert_eq!(with_vault_module(text, "missing", "x", true).unwrap(), None);
        // An entry edit keeps the vault's switches.
        let raw = RawEntry {
            id: "a".into(),
            path: "/srv/a".into(),
            ..Default::default()
        };
        let kept = with_vault(text, &raw).unwrap();
        assert_eq!(parse(&kept, base).unwrap()[0].modules, ["gone"]);
        assert!(modules_of("[modules]\nenabled = \"x\"\n").is_err());
    }

    #[test]
    fn rejects_bad_content_roots() {
        for roots in [
            "[\"\"]",
            "[\"/\"]",
            "[\"a/../b\"]",
            "[\"a//b\"]",
            "[\"a\\\\b\"]",
        ] {
            let text = format!("[[vaults]]\nid = \"a\"\npath = \"p\"\ncontent_roots = {roots}\n");
            assert!(parse(&text, Path::new("/data")).is_err(), "{roots}");
        }
    }

    #[test]
    fn templates_folder_defaults_and_refusals() {
        let base = Path::new("/data");
        let entry = |extra: &str| {
            parse(
                &format!("[[vaults]]\nid = \"a\"\npath = \"/srv/a\"\n{extra}\n"),
                base,
            )
            .map(|e| e[0].clone())
        };
        assert_eq!(entry("").unwrap().templates_folder(), "templates");
        assert_eq!(
            entry("content_roots = [\"docs\", \"foam\"]")
                .unwrap()
                .templates_folder(),
            "docs/templates"
        );
        let set = entry("templates = \" meta/templates/ \"").unwrap();
        assert_eq!(set.templates.as_deref(), Some("meta/templates"));
        assert_eq!(set.templates_folder(), "meta/templates");
        // Empty = the default.
        assert_eq!(entry("templates = \"\"").unwrap().templates, None);
        assert_eq!(
            entry("content_roots = [\"docs\"]\ntemplates = \"docs/t\"")
                .unwrap()
                .templates_folder(),
            "docs/t"
        );
        for (bad, why) in [
            ("/meta/templates", "absolute"),
            ("/", "absolute"),
            ("///", "absolute"),
            ("../x", "\"..\""),
            ("a/../b", "\"..\""),
            (".obsidian/t", "hidden"),
            ("a/./b", "hidden"),
            ("a//b", "empty"),
            ("a\\\\b", "absolute"),
            ("C:/t", "absolute"),
        ] {
            let err = entry(&format!("templates = \"{bad}\"")).unwrap_err();
            assert!(err.contains(why), "{bad}: {err}");
        }
        let outside = entry("content_roots = [\"docs\"]\ntemplates = \"meta/t\"").unwrap_err();
        assert!(outside.contains("content roots"), "{outside}");
        // A prefix of a root's name is not inside it.
        assert!(entry("content_roots = [\"docs\"]\ntemplates = \"docsx\"").is_err());
    }

    #[test]
    fn templates_edits_keep_the_rest_of_the_file() {
        let text = "# my vaults\n[[vaults]]\nid = \"a\" # main\npath = \"/srv/a\"\n";
        let set = with_templates(text, "a", "meta/templates/")
            .unwrap()
            .unwrap();
        assert!(
            set.contains("# my vaults") && set.contains("# main"),
            "{set}"
        );
        assert!(set.contains("templates = \"meta/templates\""), "{set}");
        let base = Path::new("/data");
        assert_eq!(
            parse(&set, base).unwrap()[0].templates.as_deref(),
            Some("meta/templates")
        );
        // An entry edit without `templates` keeps it; an empty one removes it.
        let raw = RawEntry {
            id: "a".into(),
            path: "/srv/a".into(),
            ..Default::default()
        };
        let kept = with_vault(&set, &raw).unwrap();
        assert!(kept.contains("templates = \"meta/templates\""), "{kept}");
        let cleared = with_vault(
            &kept,
            &RawEntry {
                templates: Some(" ".into()),
                ..raw
            },
        )
        .unwrap();
        assert!(!cleared.contains("templates"), "{cleared}");
        assert_eq!(
            raw_entries(&set).unwrap()[0].templates.as_deref(),
            Some("meta/templates")
        );
        assert_eq!(with_templates(text, "missing", "t").unwrap(), None);
    }

    #[test]
    fn rejects_bad_configs() {
        let base = Path::new("/data");
        assert!(parse("", base).unwrap_err().contains("no [[vaults]]"));
        assert!(parse("[[vaults]]\nid = \"a\"\n", base).is_err());
        assert!(parse("[[vaults]]\nid = \"../x\"\npath = \"p\"\n", base)
            .unwrap_err()
            .contains("must use"));
        let dup = "[[vaults]]\nid = \"a\"\npath = \"p\"\n[[vaults]]\nid = \"a\"\npath = \"q\"\n";
        assert!(parse(dup, base).unwrap_err().contains("duplicate"));
    }

    #[test]
    fn vault_flag_wins_and_missing_config_is_explained() {
        let dir = tempfile::tempdir().unwrap();
        let entries = load(dir.path(), Some(dir.path()), GitMode::Commit).unwrap();
        assert_eq!(entries[0].id, DEFAULT_VAULT_ID);
        assert_eq!(entries[0].git, GitMode::Commit);
        assert!(!entries[0].git_init);
        assert!(load(dir.path(), None, GitMode::Off)
            .unwrap_err()
            .contains("--vault"));
    }

    #[test]
    fn non_loopback_bind_needs_a_token_or_allow_open() {
        assert!(check_bind("127.0.0.1", None, false, None).is_ok());
        assert!(check_bind("::1", None, false, None).is_ok());
        assert!(check_bind("localhost", None, false, None).is_ok());
        let refused = check_bind("0.0.0.0", None, false, None).unwrap_err();
        assert!(
            refused.contains("Refusing to start: authentication is off"),
            "{refused}"
        );
        assert!(refused.contains("FLUFFMIND_ALLOW_OPEN=1"), "{refused}");
        assert!(check_bind("0.0.0.0", None, true, None).is_ok());
        assert!(check_bind("0.0.0.0", Some("secret"), false, None).is_ok());
    }

    #[test]
    fn a_pin_is_loopback_only_and_a_password_binds_anywhere() {
        assert!(check_bind("127.0.0.1", None, false, Some(Secret::Pin)).is_ok());
        for (token, open) in [(None, false), (None, true), (Some("t"), false)] {
            let refused = check_bind("192.168.1.5", token, open, Some(Secret::Pin)).unwrap_err();
            assert!(
                refused.contains("a PIN only locks a loopback instance"),
                "{refused}"
            );
            assert!(refused.contains("fluffmind set-password"), "{refused}");
        }
        assert!(check_bind("0.0.0.0", None, false, Some(Secret::Password)).is_ok());
    }

    fn a_hash() -> String {
        crate::auth::hash_secret("123456").unwrap()
    }

    #[test]
    fn the_lock_is_read_from_the_auth_table() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load_lock(dir.path()).unwrap(), None, "no file");
        let write = |text: &str| std::fs::write(dir.path().join(CONFIG_FILE), text).unwrap();

        write("[[vaults]]\nid = \"a\"\npath = \"p\"\n");
        assert_eq!(load_lock(dir.path()).unwrap(), None, "no [auth]");
        write("[auth]\nmode = \"none\"\nhash = \"x\"\n");
        assert_eq!(load_lock(dir.path()).unwrap(), None);
        let hash = a_hash();
        write(&format!("[auth]\nmode = \"pin\"\nhash = \"{hash}\"\n"));
        assert_eq!(
            load_lock(dir.path()).unwrap(),
            Some(Lock {
                secret: Secret::Pin,
                hash,
                pin_length: None,
            })
        );
        write("[auth]\nmode = \"users\"\n");
        assert_eq!(load_auth(dir.path()).unwrap(), Auth::Users);
        assert_eq!(
            load_lock(dir.path()).unwrap(),
            None,
            "users is no solo lock"
        );
        for (text, error) in [
            ("[auth]\nmode = \"password\"\n", "set-password"),
            ("[auth]\nmode = \"team\"\n", "must be"),
            ("[auth]\nmode = \"pin\"\nhash = \"plain\"\n", "argon2id"),
        ] {
            write(text);
            let refused = load_lock(dir.path()).unwrap_err();
            assert!(refused.contains(error), "{text}: {refused}");
        }
    }

    #[test]
    fn forward_auth_is_read_from_its_table() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load_forward_auth(dir.path()).unwrap(), None, "no file");
        let write = |text: &str| std::fs::write(dir.path().join(CONFIG_FILE), text).unwrap();
        write("[auth]\nmode = \"users\"\n");
        assert_eq!(load_forward_auth(dir.path()).unwrap(), None, "no table");
        write("[forward_auth]\nheader = \"Remote-Email\"\ntrusted_proxies = [\"10.0.0.0/8\"]\n");
        let forward = load_forward_auth(dir.path()).unwrap().unwrap();
        assert_eq!(forward.header, "remote-email");
        assert!(!forward.auto_create, "off by default");
        assert!(forward.trusts("10.9.0.1".parse().unwrap()));
        for (text, error) in [
            (
                "[forward_auth]\nheader = \"Remote-Email\"\n",
                "trusted_proxies",
            ),
            (
                "[forward_auth]\nheader = \"X\"\ntrusted_proxies = [\"::/0\"]\n",
                "every address",
            ),
        ] {
            write(text);
            let refused = load_forward_auth(dir.path()).unwrap_err();
            assert!(refused.contains(error), "{text}: {refused}");
        }
    }

    #[tokio::test]
    async fn the_admin_password_locks_a_first_start_only() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            start_auth(dir.path(), None, None).await.unwrap(),
            Auth::Open
        );
        assert_eq!(
            start_auth(dir.path(), Some(""), None).await.unwrap(),
            Auth::Open
        );
        let short = start_auth(dir.path(), Some("short"), None)
            .await
            .unwrap_err();
        assert!(short.contains("FLUFFMIND_ADMIN_PASSWORD"), "{short}");
        assert_eq!(load_lock(dir.path()).unwrap(), None, "nothing written");

        let Auth::Solo(first) = start_auth(dir.path(), Some("first password"), None)
            .await
            .unwrap()
        else {
            panic!("a password lock")
        };
        assert_eq!(first.secret, Secret::Password);
        assert_eq!(load_lock(dir.path()).unwrap(), Some(first.clone()));
        // Later starts keep the saved lock, whatever the variables say.
        let later = start_auth(dir.path(), Some("other password"), Some("a@b.c"))
            .await
            .unwrap();
        assert_eq!(later, Auth::Solo(first));
    }

    #[tokio::test]
    async fn an_admin_email_on_a_first_start_switches_to_users() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(CONFIG_FILE);
        std::fs::write(&file, "# mine\n[[vaults]]\nid = \"a\"\npath = \"p\"\n").unwrap();
        let auth = start_auth(dir.path(), Some("long enough"), Some("admin@example.org"))
            .await
            .unwrap();
        assert_eq!(auth, Auth::Users);
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.starts_with("# mine\n"), "{text}");
        assert!(!text.contains("hash"), "{text}");
        assert_eq!(load_auth(dir.path()).unwrap(), Auth::Users);
        // An email without a password changes nothing.
        let fresh = tempfile::tempdir().unwrap();
        let open = start_auth(fresh.path(), None, Some("admin@example.org"))
            .await
            .unwrap();
        assert_eq!(open, Auth::Open);
    }

    #[test]
    fn a_new_vault_id_may_not_differ_only_by_case() {
        let text = "[[vaults]]\nid = \"Notes\"\npath = \"/srv/notes\"\n";
        let raw = |id: &str| RawEntry {
            id: id.into(),
            path: "/srv/other".into(),
            ..Default::default()
        };
        let refused = with_vault(text, &raw("notes")).unwrap_err();
        assert!(refused.contains("only by case"), "{refused}");
        // The same id is an edit, another id an addition.
        assert!(with_vault(text, &raw("Notes")).is_ok());
        assert!(with_vault(text, &raw("notes2")).is_ok());
        assert_eq!(case_twin(["Notes", "x"], "NOTES").as_deref(), Some("Notes"));
        assert_eq!(case_twin(["Notes"], "Notes"), None);
    }

    #[test]
    fn vault_entries_are_edited_in_place_with_comments_kept() {
        let text = "# instance\n[[vaults]]\n# the handbook\nid = \"handbook\" # kept\npath = \"vaults/handbook\"\nname = \"Handbook\"\ngit = \"commit\"\n\n[auth]\nmode = \"users\"\n";
        let added = with_vault(
            text,
            &RawEntry {
                id: "archive".into(),
                name: Some("Old notes".into()),
                path: "/srv/archive".into(),
                content_roots: vec!["docs".into()],
                templates: None,
                git: GitMode::Sync,
                git_init: true,
            },
        )
        .unwrap();
        let entries = parse(&added, Path::new("/data")).unwrap();
        assert_eq!(
            entries.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            ["handbook", "archive"]
        );
        assert_eq!(entries[1].name.as_deref(), Some("Old notes"));
        assert_eq!(entries[1].content_roots, ["docs"]);
        assert_eq!((entries[1].git, entries[1].git_init), (GitMode::Sync, true));
        assert_eq!(load_auth_text(&added), "users");

        let changed = with_vault(
            &added,
            &RawEntry {
                id: "handbook".into(),
                path: "vaults/hb".into(),
                ..Default::default()
            },
        )
        .unwrap();
        for kept in [
            "# instance",
            "# the handbook",
            "# kept",
            "name = \"Handbook\"",
        ] {
            assert!(changed.contains(kept), "{kept}: {changed}");
        }
        let entries = parse(&changed, Path::new("/data")).unwrap();
        assert_eq!(entries[0].path, Path::new("/data/vaults/hb"));
        assert_eq!(entries[0].git, GitMode::Off, "a default is left out");
        assert!(!changed.contains("git = \"commit\""), "{changed}");
        assert_eq!(raw_entries(&changed).unwrap()[0].path, "vaults/hb");

        let removed = without_vault(&changed, "handbook").unwrap().unwrap();
        assert_eq!(parse(&removed, Path::new("/")).unwrap()[0].id, "archive");
        // Comments above an entry go with it; the rest stays.
        assert!(!removed.contains("handbook"), "{removed}");
        assert_eq!(load_auth_text(&removed), "users");
        assert_eq!(without_vault(&removed, "nope").unwrap(), None);
        // A blank file gets its first entry.
        let first = with_vault(
            "",
            &RawEntry {
                id: "a".into(),
                path: "a".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(parse(&first, Path::new("/d")).unwrap()[0].id, "a");
        assert!(with_vault("vaults = []\n", &RawEntry::default()).is_err());
    }

    fn load_auth_text(text: &str) -> String {
        let raw: RawAuthFile = toml::from_str(text).unwrap();
        raw.auth.mode.unwrap()
    }

    #[test]
    fn a_team_instance_may_start_without_vaults() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load_entries(dir.path()).unwrap(), vec![]);
        std::fs::write(dir.path().join(CONFIG_FILE), "[auth]\nmode = \"users\"\n").unwrap();
        assert_eq!(load_entries(dir.path()).unwrap(), vec![]);
    }

    fn entry(id: &str, path: &Path) -> VaultEntry {
        VaultEntry {
            id: id.into(),
            path: path.to_path_buf(),
            ..Default::default()
        }
    }

    #[test]
    fn vault_roots_cannot_reach_beyond_a_folder_of_notes() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        let vaults = root.path().join("vaults");
        std::fs::create_dir_all(data.join("inside")).unwrap();
        std::fs::create_dir_all(vaults.join("a/sub")).unwrap();
        std::fs::create_dir_all(vaults.join("b")).unwrap();
        let check = |entries: &[VaultEntry]| check_roots(entries, Some(&data));
        let refused = |entries: &[VaultEntry], why: &str| {
            let error = check(entries).unwrap_err();
            assert!(error.contains(why), "{why}: {error}");
        };

        // Siblings, a folder still to create, a `..` that resolves: fine.
        let a = entry("a", &vaults.join("a"));
        let b = entry("b", &data.join("../vaults/b"));
        let new = entry("new", &vaults.join("not/yet"));
        assert!(check(&[a.clone(), b.clone(), new]).is_ok());
        assert!(check(&[entry("x", &vaults.join("missing/../b"))]).is_err());

        refused(&[entry("x", Path::new("/"))], "filesystem root");
        for dir in ["/etc", "/usr/bin", "/proc", "/dev"] {
            refused(&[entry("x", Path::new(dir))], "system folder");
        }
        if let Some(home) = home_dir() {
            refused(&[entry("x", &home)], "home folder");
            refused(&[entry("x", home.parent().unwrap())], "home folder");
        }
        for path in [
            data.clone(),
            data.join("inside"),
            data.join("vaults/new"),
            root.path().to_path_buf(),
        ] {
            refused(&[entry("x", &path)], "data dir");
        }
        // A pre-R5a relative path gets told how to move it.
        let old = parse("[[vaults]]\nid = \"x\"\npath = \"notes\"\n", &data).unwrap();
        refused(&old, "Move the folder out of the data dir");
        // Overlapping vaults: one would open the other.
        refused(
            &[a.clone(), entry("sub", &vaults.join("a/sub"))],
            "inside vault \"a\"",
        );
        refused(
            &[entry("sub", &vaults.join("a/sub")), a.clone()],
            "vault \"sub\"",
        );
        refused(
            &[a.clone(), entry("same", &vaults.join("a/../a"))],
            "vault \"a\"",
        );
        refused(&[a, entry("all", &vaults)], "vault \"a\"");
        #[cfg(unix)]
        {
            let link = vaults.join("etc-link");
            std::os::unix::fs::symlink("/etc", &link).unwrap();
            refused(&[entry("x", &link)], "system folder");
            let into_data = vaults.join("data-link");
            std::os::unix::fs::symlink(&data, &into_data).unwrap();
            refused(&[entry("x", &into_data.join("sub"))], "data dir");
        }
    }

    #[test]
    fn the_default_vault_path_follows_the_variable_then_the_volume_then_documents() {
        let home = tempfile::tempdir().unwrap();
        let none = home.path().join("no-volume");
        let env = |v: &str| Some(OsString::from(v));
        assert_eq!(
            default_vault_path(env(""), home.path(), Some(home.path())),
            None
        );
        assert_eq!(
            default_vault_path(env("/srv/notes"), home.path(), None),
            Some((PathBuf::from("/srv/notes"), true)),
            "explicit wins over the volume"
        );
        let volume = tempfile::tempdir().unwrap();
        assert_eq!(
            default_vault_path(None, volume.path(), Some(home.path())),
            Some((volume.path().join("notes"), false))
        );
        assert_eq!(
            default_vault_path(None, &none, Some(home.path())),
            Some((home.path().join("FluffMind/notes"), false))
        );
        std::fs::create_dir(home.path().join("Documents")).unwrap();
        assert_eq!(
            default_vault_path(None, &none, Some(home.path())),
            Some((home.path().join("Documents/FluffMind/notes"), false))
        );
        assert_eq!(default_vault_path(None, &none, None), None);
    }

    #[test]
    fn the_default_modules_are_written_once_and_a_switch_off_stays() {
        let data = tempfile::tempdir().unwrap();
        let data = data.path();
        ensure_default_modules(data).unwrap();
        assert_eq!(load_modules(data).unwrap(), ["webdav", "s3"]);

        let off = with_instance_module(&config_text(data).unwrap(), "s3", false).unwrap();
        let off = with_instance_module(&off, "webdav", false).unwrap();
        save_config(data, &off).unwrap();
        ensure_default_modules(data).unwrap();
        assert!(load_modules(data).unwrap().is_empty());

        // A choice written before the flag existed is kept, and still marked done.
        let kept = "# mine\n[modules]\nenabled = [\"s3\"]\n";
        std::fs::write(data.join(CONFIG_FILE), kept).unwrap();
        ensure_default_modules(data).unwrap();
        assert_eq!(load_modules(data).unwrap(), ["s3"]);
        let text = config_text(data).unwrap();
        assert!(
            text.contains("# mine") && text.contains("default_modules = false"),
            "{text}"
        );
    }

    #[test]
    fn the_default_vault_is_created_on_a_fresh_data_dir_only() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        let notes = root.path().join("vaults/notes");
        // Off: nothing written.
        assert_eq!(ensure_default_vault(&data, None).unwrap(), None);
        assert!(!data.join(CONFIG_FILE).exists());

        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join(CONFIG_FILE), "# mine\n[auth]\nmode = \"users\"\n").unwrap();
        let created = ensure_default_vault(&data, Some(&notes)).unwrap().unwrap();
        assert_eq!(created, canonical_root(&notes).unwrap());
        assert!(notes.is_dir());
        let text = config_text(&data).unwrap();
        assert!(text.contains("# mine"), "{text}");
        assert_eq!(load_auth(&data).unwrap(), Auth::Users);
        let entries = parse(&text, &data).unwrap();
        assert_eq!(
            (entries[0].id.as_str(), &entries[0].path),
            ("notes", &created)
        );

        // Once a vault exists, or existed: never again.
        assert_eq!(ensure_default_vault(&data, Some(&notes)).unwrap(), None);
        let emptied = without_vault(&text, "notes").unwrap().unwrap();
        save_config(&data, &emptied).unwrap();
        assert_eq!(ensure_default_vault(&data, Some(&notes)).unwrap(), None);
        assert!(load_entries(&data).unwrap().is_empty());

        // A hand-written vault (no flag) also keeps it away.
        let other = tempfile::tempdir().unwrap();
        let text = format!("[[vaults]]\nid = \"a\"\npath = \"{}\"\n", notes.display());
        std::fs::write(other.path().join(CONFIG_FILE), &text).unwrap();
        assert_eq!(
            ensure_default_vault(other.path(), Some(&notes)).unwrap(),
            None
        );
        assert_eq!(config_text(other.path()).unwrap(), text, "untouched");
    }

    #[test]
    fn a_default_vault_path_that_fails_the_checks_is_refused() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        for path in [data.join("notes"), PathBuf::from("/etc/notes")] {
            let refused = ensure_default_vault(&data, Some(&path)).unwrap_err();
            assert!(refused.contains("FLUFFMIND_DEFAULT_VAULT"), "{refused}");
            assert!(!data.join(CONFIG_FILE).exists(), "nothing written");
        }
    }

    #[tokio::test]
    async fn saving_the_lock_keeps_the_rest_of_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(CONFIG_FILE);
        std::fs::write(
            &file,
            "# my notes\n[[vaults]]\nid = \"a\"\npath = \"p\"\n\n[auth]\nmode = \"pin\" # was a PIN\nhash = \"old\"\n",
        )
        .unwrap();
        let lock = Lock {
            secret: Secret::Password,
            hash: a_hash(),
            pin_length: None,
        };
        save_lock(dir.path(), &lock).await.unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.starts_with("# my notes\n[[vaults]]"), "{text}");
        assert_eq!(load_lock(dir.path()).unwrap(), Some(lock.clone()));
        assert_eq!(parse(&text, dir.path()).unwrap()[0].id, "a");

        // A fresh data dir gets a file with the [auth] table only.
        let fresh = dir.path().join("new");
        save_lock(&fresh, &lock).await.unwrap();
        assert_eq!(load_lock(&fresh).unwrap(), Some(lock));
    }

    #[tokio::test]
    async fn a_pin_keeps_its_length_for_the_lock_page() {
        let dir = tempfile::tempdir().unwrap();
        let pin = Lock::new(Secret::Pin, "12345678").unwrap();
        assert_eq!(pin.pin_length, Some(8));
        save_lock(dir.path(), &pin).await.unwrap();
        let text = std::fs::read_to_string(dir.path().join(CONFIG_FILE)).unwrap();
        assert!(text.contains("pin_length = 8"), "{text}");
        assert_eq!(load_lock(dir.path()).unwrap(), Some(pin));
        // A password drops it; a PIN too long for the page has none (pasted whole).
        let password = Lock::new(Secret::Password, "long enough").unwrap();
        save_lock(dir.path(), &password).await.unwrap();
        let text = std::fs::read_to_string(dir.path().join(CONFIG_FILE)).unwrap();
        assert!(!text.contains("pin_length"), "{text}");
        assert_eq!(
            Lock::new(Secret::Pin, &"1".repeat(13)).unwrap().pin_length,
            None
        );
        // A hand-edited length out of range counts as none.
        let hash = a_hash();
        std::fs::write(
            dir.path().join(CONFIG_FILE),
            format!("[auth]\nmode = \"pin\"\nhash = \"{hash}\"\npin_length = 99\n"),
        )
        .unwrap();
        assert_eq!(load_lock(dir.path()).unwrap().unwrap().pin_length, None);
    }

    #[test]
    fn sync_targets_parse_and_keep_one_two_way_source() {
        let base = Path::new("/data");
        let text = "[[vaults]]\nid = \"n\" # mine\npath = \"/srv/n\"\n\n[[vaults.sync]]\nid = \"nas\" # the NAS\nkind = \"webdav\"\nmode = \"sync\"\nurl = \"https://nas\"\nport = 8443\n\n[[vaults.sync]]\nid = \"b2\"\nkind = \"s3\"\nmode = \"backup\"\ninterval = 60\n";
        let entries = parse(text, base).unwrap();
        let sync = &entries[0].sync;
        assert_eq!(sync.len(), 2);
        assert_eq!(
            (sync[0].mode, sync[0].interval_minutes),
            (SyncMode::Sync, DEFAULT_SYNC_INTERVAL)
        );
        assert_eq!(sync[0].settings["url"], "https://nas");
        assert_eq!(sync[0].settings["port"], 8443);
        assert_eq!(
            (sync[1].mode, sync[1].interval_minutes),
            (SyncMode::Backup, 60)
        );

        // B3a: a second two-way source names the first; backups are always fine.
        let second = text.replace("mode = \"backup\"", "mode = \"sync\"");
        let error = parse(&second, base).unwrap_err();
        assert!(
            error.contains("sync target \"b2\"") && error.contains("sync target \"nas\""),
            "{error}"
        );
        let git = text.replace("path = \"/srv/n\"", "path = \"/srv/n\"\ngit = \"sync\"");
        let error = parse(&git, base).unwrap_err();
        assert!(error.contains("Git (git = \"sync\")"), "{error}");
        let backups = git.replace("mode = \"sync\"", "mode = \"backup\"");
        assert_eq!(parse(&backups, base).unwrap()[0].sync.len(), 2);
        let github = backups.replace(
            "git = \"sync\"",
            "remote = \"git@github.com:o/r.git\"\nbranch = \"main\"",
        );
        assert!(parse(&github, base).is_ok());
        let github = github.replacen("mode = \"backup\"", "mode = \"sync\"", 1);
        let error = parse(&github, base).unwrap_err();
        assert!(error.contains("GitHub repository"), "{error}");

        for bad in [
            "mode = \"mirror\"",
            "mode = \"sync\"\ninterval = 0",
            "mode = \"sync\"\nencrypt = \"yes\"",
            "mode = \"sync\"\nnested = { a = 1 }",
        ] {
            let text = text.replacen("mode = \"sync\"", bad, 1);
            assert!(parse(&text, base).is_err(), "{bad}");
        }
        let duplicate = text.replace("id = \"b2\"", "id = \"nas\"");
        assert!(parse(&duplicate, base).unwrap_err().contains("duplicate"));

        // Edits keep comments and unknown keys elsewhere; a replaced target drops its old keys.
        let mut nas = sync[0].clone();
        nas.settings.remove("port");
        nas.mode = SyncMode::Backup;
        let edited = with_sync_target(text, "n", &nas).unwrap().unwrap();
        assert!(
            edited.contains("# mine") && edited.contains("# the NAS"),
            "{edited}"
        );
        assert!(!edited.contains("port"), "{edited}");
        let entries = parse(&edited, base).unwrap();
        assert_eq!(entries[0].sync[0], nas);
        let added = SyncTarget {
            id: "c".into(),
            encrypt: true,
            ..nas.clone()
        };
        let edited = with_sync_target(&edited, "n", &added).unwrap().unwrap();
        assert_eq!(parse(&edited, base).unwrap()[0].sync[2], added);
        let edited = without_sync_target(&edited, "n", "nas").unwrap().unwrap();
        let ids: Vec<String> = parse(&edited, base).unwrap()[0]
            .sync
            .iter()
            .map(|t| t.id.clone())
            .collect();
        assert_eq!(ids, ["b2", "c"]);
        assert!(edited.contains("# mine"), "{edited}");
        assert_eq!(with_sync_target(&edited, "x", &added).unwrap(), None);
        assert_eq!(without_sync_target(&edited, "n", "x").unwrap(), None);
    }
}
