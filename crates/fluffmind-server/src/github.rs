//! GitHub vaults (owner decisions 2026-12-08): a vault cloned from a GitHub repository, kept
//! up to date and snapshotted back to it with the R3 engine (`snapshot.rs`).
//!
//! - **Access**: a private repository is reached over SSH with a per-vault ed25519 deploy key
//!   the server generates. The private key stays in `<data dir>/keys/<vault>/id_ed25519` (0600) and never
//!   leaves the server: no route answers it, no message prints it. The public key goes into
//!   GitHub → repository → Settings → Deploy keys ("Allow write access" for push). A public
//!   `https://` repository needs no key, and commits only (no credentials to push with).
//! - **Transport**: `github.com` only (`parse_repo_url`), never `file://`, `ext::`, a local
//!   path or credentials in the URL. SSH runs with the vault's key alone (`IdentitiesOnly`,
//!   no agent, no `~/.ssh/config`), `BatchMode`, and `StrictHostKeyChecking=yes` against
//!   GitHub's host keys pinned in the binary (`KNOWN_HOSTS`): no trust on first use. Every git
//!   call has the snapshot hardening plus `snapshot::git_command`'s remote rules.
//! - **Clone**: into a new folder that passes `config::check_roots`, full history (rebase
//!   needs it) under a size and time cap, no submodule, no checkout before the repository's
//!   `.gitattributes` are read: one that declares a filter driver (Git LFS…) is refused, and
//!   the folder removed again on any failure.
//! - **Updates**: `update = "auto"` rebases local snapshots on new commits of the branch every
//!   `update_interval` minutes (a conflict → `diverged`), `notify` only fetches and the UI
//!   offers "Apply". Snapshots are `sync` over SSH; a push refused for lack of write access
//!   falls back to commit only (`Snapshotter`).
//!
//! - **Writer** (ADR-034 § 5): an owner's "Claim writer" commits `.fluffmind/writer.toml`
//!   naming this instance; another instance fetching it stops pushing (`foreign-writer`).
//!
//! Admins (the solo owner, a team admin): `GET|POST|DELETE /api/admin/vaults/{id}/key`
//! (`POST { rotate? }`), `POST …/branches` (`{ url }`), `POST …/clone` (`{ url, branch, path,
//! name?, update?, intervalMinutes? }`), `PATCH …/git` (`{ update?, intervalMinutes? }`). Vault
//! owners: `GET /api/vaults/{vault}/git`, `POST …/git/check`, `POST …/git/apply`, `POST
//! …/git/claim` (any vault whose snapshots push, GitHub or Git `sync`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{Path as UrlPath, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::{json, Value};

use crate::config::{self, GitRemote, RawEntry};
use crate::server::{json_body, snapshotter, ApiError, Shared};
use crate::snapshot::{
    check_tree, run_git, run_git_capped, GitMode, Manual, RemoteEnv, UpdateMode,
    MAX_DOWNLOAD_BYTES, MAX_TREE_BYTES, MAX_TREE_FILES,
};
use crate::team::{
    apply, bad, entry_json, not_editable, optional_bool, server_error, str_field, valid_name,
    vault_config,
};

/// GitHub's SSH host keys (`gh api meta --jq .ssh_keys`, checked 2026-12-08). A new GitHub key
/// needs a new release: no key is ever learned from the network.
const KNOWN_HOSTS: &str = "\
github.com ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl
github.com ecdsa-sha2-nistp256 AAAAE2VjZHNhLXNoYTItbmlzdHAyNTYAAAAIbmlzdHAyNTYAAABBBEmKSENjQEezOmxkZMy7opKgwFB9nkt5YRrYMjNuG5N87uRgg6CLrbo5wAdT/y6v0mKV0U2w0WZ2YB/++Tpockg=
github.com ssh-rsa AAAAB3NzaC1yc2EAAAADAQABAAABgQCj7ndNxQowgcQnjshcLrqPEiiphnt+VTTvDP6mHBL9j1aNUkY4Ue1gvwnGLVlOhGeYrnZaMgRK6+PKCUXaDbC7qtbW8gIkhL7aGCsOr/C56SJMy/BCZfxd1nWzAOxSDPgVsmerOBYfNqltV9/hWCqBywINIR+5dIg6JTJ72pcEpEjcYgXkE2YEFXV1JHnsKgbLWNlhScqb2UmyRkQyytRLtL+38TGxkxCflmO+5Z8CSSNY7GidjMIZ7Q4zMjA2n1nGrlTDkzwDCsw+wqFPGQA179cnfGWOWRVruj16z6XyvxvjJwbz0wQZ75XK5tKSb7FNyeIEs4TT4jk+S4dhPeAUC5y+bDYirYgM4GC7uEnztnZyaVWQ7B381AK4Qdrwt51ZqExKbQpTUNn+EjqoTwvqNj4kqx5QUCI0ThS/YkOxJCXmPUWZbhjpCg56i+2aB6CmK2JGhn57K5mj0MNdBXA4/WnwH6XoPWJzK5Nyu2zB3nAZp+S5hpQs+p1vN1/wsjk=
";

/// Under the data dir (owner-only): `keys/<vault>/` holds one vault's deploy key and nothing
/// else, so no vault id can name another vault's file; the pinned `known_hosts` sits outside
/// `keys/`, so no vault id can name it either.
const KEYS_DIR: &str = "keys";
const PRIVATE_KEY: &str = "id_ed25519";
const PUBLIC_KEY: &str = "id_ed25519.pub";
const KNOWN_HOSTS_FILE: &str = "github_known_hosts";

pub const DEFAULT_INTERVAL_MINUTES: u64 = 5;
pub const MAX_INTERVAL_MINUTES: u64 = 24 * 60;

/// A clone that runs longer or downloads more (`MAX_DOWNLOAD_BYTES`) is stopped and its
/// folder removed.
const CLONE_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const LS_REMOTE_TIMEOUT: Duration = Duration::from_secs(60);
const LOCAL_TIMEOUT: Duration = Duration::from_secs(60);

// --- URLs ------------------------------------------------------------------------------------

/// A repository URL as the vault keeps it.
#[derive(Debug, PartialEq, Eq)]
pub struct RepoUrl {
    /// `git@github.com:owner/repo.git` or `https://github.com/owner/repo.git`.
    pub url: String,
    pub ssh: bool,
}

/// An owner or repository name: GitHub's characters, never one that git could read as an
/// option or a relative path.
fn valid_segment(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && !s.starts_with(['-', '.'])
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// `https://github.com/o/r[.git][/]`, `git@github.com:o/r[.git]` or
/// `ssh://git@github.com/o/r[.git]`; anything else (another host, `http://`, `file://`,
/// `ext::`, a local path, credentials, a port, a query) is refused.
pub fn parse_repo_url(input: &str) -> Result<RepoUrl, String> {
    let refused = || {
        "Only GitHub repositories: https://github.com/owner/repo or git@github.com:owner/repo.git"
            .to_string()
    };
    let input = input.trim();
    let (ssh, path) = if let Some(path) = input.strip_prefix("https://github.com/") {
        (false, path.strip_suffix('/').unwrap_or(path))
    } else if let Some(path) = input
        .strip_prefix("git@github.com:")
        .or_else(|| input.strip_prefix("ssh://git@github.com/"))
    {
        (true, path)
    } else {
        return Err(refused());
    };
    let path = path.strip_suffix(".git").unwrap_or(path);
    let Some((owner, repo)) = path.split_once('/') else {
        return Err(refused());
    };
    if !valid_segment(owner) || !valid_segment(repo) {
        return Err(refused());
    }
    Ok(RepoUrl {
        url: if ssh {
            format!("git@github.com:{owner}/{repo}.git")
        } else {
            format!("https://github.com/{owner}/{repo}.git")
        },
        ssh,
    })
}

/// A branch name git accepts (`git check-ref-format --branch`, conservatively) that cannot
/// be read as an option.
pub fn valid_branch(b: &str) -> bool {
    !b.is_empty()
        && b.len() <= 200
        && !b.starts_with(['-', '/', '.'])
        && !b.ends_with(['/', '.'])
        && !b.ends_with(".lock")
        && !b.contains("..")
        && !b.contains("//")
        && !b.contains("@{")
        && b.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
}

// --- Deploy keys -----------------------------------------------------------------------------

/// The vault's own key folder, `keys/<vault>/`. Callers pass a checked id
/// (`config::is_valid_id`: no `/`, never `.` or `..`).
fn vault_keys(data_dir: &Path, vault: &str) -> PathBuf {
    debug_assert!(config::is_valid_id(vault), "{vault}");
    data_dir.join(KEYS_DIR).join(vault)
}

/// The vault's private deploy key.
pub fn key_file(data_dir: &Path, vault: &str) -> PathBuf {
    vault_keys(data_dir, vault).join(PRIVATE_KEY)
}

fn public_file(data_dir: &Path, vault: &str) -> PathBuf {
    vault_keys(data_dir, vault).join(PUBLIC_KEY)
}

pub fn public_key(data_dir: &Path, vault: &str) -> Option<String> {
    if !config::is_valid_id(vault) {
        return None;
    }
    std::fs::read_to_string(public_file(data_dir, vault))
        .ok()
        .map(|k| k.trim().to_string())
}

/// A new deploy key for `vault` (replacing any): writes both halves, returns the public one.
pub fn create_key(data_dir: &Path, vault: &str) -> Result<String, String> {
    if !config::is_valid_id(vault) {
        return Err(format!("\"{vault}\" is not a vault id"));
    }
    let mut seed = [0u8; 32];
    let mut check = [0u8; 4];
    getrandom::fill(&mut seed).map_err(|e| e.to_string())?;
    getrandom::fill(&mut check).map_err(|e| e.to_string())?;
    let (private, public) = openssh_ed25519(
        &seed,
        u32::from_be_bytes(check),
        &format!("fluffmind-{vault}"),
    );
    seed.fill(0);
    crate::fsio::write_private(&key_file(data_dir, vault), private.as_bytes())
        .map_err(|e| format!("deploy key: {e}"))?;
    crate::fsio::write_private(
        &public_file(data_dir, vault),
        format!("{public}\n").as_bytes(),
    )
    .map_err(|e| format!("deploy key: {e}"))?;
    Ok(public)
}

/// Removes the vault's key folder; false when there was none.
pub fn delete_key(data_dir: &Path, vault: &str) -> std::io::Result<bool> {
    if !config::is_valid_id(vault) {
        return Ok(false);
    }
    match std::fs::remove_dir_all(vault_keys(data_dir, vault)) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

fn put_string(out: &mut Vec<u8>, data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(data);
}

/// An ed25519 key pair in OpenSSH's formats: the unencrypted `openssh-key-v1` private key
/// (PROTOCOL.key) and the `authorized_keys` line.
fn openssh_ed25519(seed: &[u8; 32], check: u32, comment: &str) -> (String, String) {
    let public = ed25519_dalek::SigningKey::from_bytes(seed)
        .verifying_key()
        .to_bytes();
    let mut blob = Vec::new();
    put_string(&mut blob, b"ssh-ed25519");
    put_string(&mut blob, &public);

    let mut secret = Vec::with_capacity(64);
    secret.extend(seed);
    secret.extend(public);
    let mut section = Vec::new();
    section.extend(check.to_be_bytes());
    section.extend(check.to_be_bytes());
    put_string(&mut section, b"ssh-ed25519");
    put_string(&mut section, &public);
    put_string(&mut section, &secret);
    put_string(&mut section, comment.as_bytes());
    // Padded to the cipher block size ("none": 8) with 1, 2, 3…
    for pad in 1..=8u8 {
        if section.len() % 8 == 0 {
            break;
        }
        section.push(pad);
    }

    let mut key = b"openssh-key-v1\0".to_vec();
    put_string(&mut key, b"none");
    put_string(&mut key, b"none");
    put_string(&mut key, b"");
    key.extend(1u32.to_be_bytes());
    put_string(&mut key, &blob);
    put_string(&mut key, &section);
    let encoded = STANDARD.encode(&key);
    let lines: Vec<&str> = encoded
        .as_bytes()
        .chunks(70)
        .map(|chunk| std::str::from_utf8(chunk).expect("base64 is ASCII"))
        .collect();
    secret.fill(0);
    section.fill(0);
    key.fill(0);
    let private = format!(
        "-----BEGIN OPENSSH PRIVATE KEY-----\n{}\n-----END OPENSSH PRIVATE KEY-----\n",
        lines.join("\n")
    );
    (
        private,
        format!("ssh-ed25519 {} {comment}", STANDARD.encode(&blob)),
    )
}

// --- Transport -------------------------------------------------------------------------------

/// `'…'` for the shell that runs `GIT_SSH_COMMAND`.
fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// How git reaches a GitHub vault's remote: over SSH, `ssh` with the vault's deploy key only
/// and GitHub's pinned host keys (written to the data dir on each call, so an edited file is
/// put back); over `https://`, no SSH at all.
pub fn remote_env(
    data_dir: &Path,
    vault: &str,
    ssh: &Path,
    over_ssh: bool,
) -> Result<RemoteEnv, String> {
    if !over_ssh {
        return Ok(RemoteEnv { ssh_command: None });
    }
    let known_hosts = data_dir.join(KNOWN_HOSTS_FILE);
    crate::fsio::write_private(&known_hosts, KNOWN_HOSTS.as_bytes())
        .map_err(|e| format!("{}: {e}", known_hosts.display()))?;
    let path = |p: &Path| shell_quote(&p.to_string_lossy());
    Ok(RemoteEnv {
        ssh_command: Some(format!(
            "{} -F /dev/null -i {} -o IdentitiesOnly=yes -o IdentityAgent=none -o BatchMode=yes -o StrictHostKeyChecking=yes -o UserKnownHostsFile={} -o GlobalKnownHostsFile=/dev/null -o UpdateHostKeys=no -o ConnectTimeout=20",
            path(ssh),
            path(&key_file(data_dir, vault)),
            path(&known_hosts),
        )),
    })
}

/// Git's answer, with a hint for the usual GitHub refusals.
fn explain(stderr: String) -> String {
    let lower = stderr.to_ascii_lowercase();
    let hint = if lower.contains("permission denied (publickey)") {
        "GitHub refused the deploy key: add it to the repository (Settings → Deploy keys), then try again"
    } else if lower.contains("host key verification failed") {
        "github.com did not show its known host key: connection refused"
    } else if lower.contains("repository not found")
        || lower.contains("does not appear to be a git repository")
    {
        "Repository not found: check the URL, and for a private repository add the deploy key to it"
    } else {
        return stderr;
    };
    format!("{hint} ({})", stderr.lines().last().unwrap_or("").trim())
}

/// `{ branches, default }` of `url` (`git ls-remote`), `default` = the remote's `HEAD`.
pub async fn list_branches(
    git: &Path,
    cwd: &Path,
    url: &str,
    env: &RemoteEnv,
) -> Result<(Vec<String>, Option<String>), String> {
    let out = run_git(
        git,
        cwd,
        &["ls-remote", "--symref", url, "HEAD", "refs/heads/*"],
        Some(env),
        LS_REMOTE_TIMEOUT,
    )
    .await
    .map_err(explain)?;
    Ok(parse_ls_remote(&out))
}

fn parse_ls_remote(out: &str) -> (Vec<String>, Option<String>) {
    let mut branches = Vec::new();
    let mut default = None;
    for line in out.lines() {
        if let Some(head) = line
            .strip_prefix("ref: refs/heads/")
            .and_then(|l| l.strip_suffix("\tHEAD"))
        {
            // The default branch is preselected, so it passes the same check as the list.
            default = Some(head.to_string()).filter(|h| valid_branch(h));
        } else if let Some((_, name)) = line.split_once("\trefs/heads/") {
            if valid_branch(name) {
                branches.push(name.to_string());
            }
        }
    }
    branches.sort();
    (branches, default)
}

/// Whether a `.gitattributes` text sets a `filter` attribute (a driver git would run on
/// checkout and add, configured outside the repository: Git LFS and the like).
fn declares_filter(text: &str) -> bool {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .any(|l| {
            l.split_whitespace()
                .skip(1)
                .any(|a| a.starts_with("filter="))
        })
}

/// Clones `branch` of `url` into `target` (which must not exist), then checks it out; on any
/// failure the folder is removed. The folder is created here, exclusively: of two clones into
/// one path, the second fails before git runs and never removes the first one's folder.
pub async fn clone(
    git: &Path,
    cwd: &Path,
    url: &str,
    branch: &str,
    target: &Path,
    env: &RemoteEnv,
) -> Result<(), String> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    if let Err(e) = std::fs::create_dir(target) {
        return Err(if e.kind() == std::io::ErrorKind::AlreadyExists {
            format!("{} already exists: choose a new folder", target.display())
        } else {
            format!("{}: {e}", target.display())
        });
    }
    let result = clone_checked(git, cwd, url, branch, target, env).await;
    if result.is_err() {
        let _ = std::fs::remove_dir_all(target);
    }
    result
}

async fn clone_checked(
    git: &Path,
    cwd: &Path,
    url: &str,
    branch: &str,
    target: &Path,
    env: &RemoteEnv,
) -> Result<(), String> {
    let dest = target.to_string_lossy();
    // No checkout yet: no file of the repository is written before its attributes are read.
    let args = [
        "clone",
        "-q",
        "--no-checkout",
        "--no-recurse-submodules",
        "--single-branch",
        "--branch",
        branch,
        "--origin",
        "origin",
        "--",
        url,
        &dest,
    ];
    run_git_capped(
        git,
        cwd,
        &args,
        Some(env),
        CLONE_TIMEOUT,
        target,
        MAX_DOWNLOAD_BYTES,
    )
    .await
    .map_err(explain)?;
    // The checkout's size, counted before it is written (a few KB of pack can expand to GBs).
    check_tree(
        git,
        target,
        "HEAD",
        Some(env),
        MAX_TREE_BYTES,
        MAX_TREE_FILES,
    )
    .await?;
    let ls_tree = ["ls-tree", "-r", "-z", "--name-only", "HEAD"];
    let files = run_git(git, target, &ls_tree, Some(env), LOCAL_TIMEOUT).await?;
    for name in files
        .split('\0')
        .filter(|n| *n == ".gitattributes" || n.ends_with("/.gitattributes"))
    {
        let spec = format!("HEAD:{name}");
        let text = run_git(
            git,
            target,
            &["cat-file", "blob", &spec],
            Some(env),
            LOCAL_TIMEOUT,
        )
        .await?;
        if declares_filter(&text) {
            return Err(format!(
                "{name} declares a filter (Git LFS or another filter driver): Fluffmind never runs one, so this repository cannot be a vault"
            ));
        }
    }
    let checkout = ["reset", "-q", "--hard", "HEAD"];
    run_git(git, target, &checkout, Some(env), LOCAL_TIMEOUT).await?;
    Ok(())
}

// --- Routes ----------------------------------------------------------------------------------

/// Admin routes (`Need::Admin` in team mode; the solo owner otherwise).
pub(crate) fn admin_routes() -> Router<Shared> {
    Router::new()
        .route(
            "/api/admin/vaults/{id}/key",
            get(get_key).post(post_key).delete(delete_key_route),
        )
        .route("/api/admin/vaults/{id}/branches", post(branches))
        .route("/api/admin/vaults/{id}/clone", post(clone_route))
        .route("/api/admin/vaults/{id}/git", patch(patch_git))
}

/// Vault-owner routes (`Need::Vault(_, Owner)`).
pub(crate) fn vault_routes() -> Router<Shared> {
    Router::new()
        .route("/api/vaults/{vault}/git", get(git_status))
        .route("/api/vaults/{vault}/git/check", post(check_now))
        .route("/api/vaults/{vault}/git/apply", post(apply_update))
        .route("/api/vaults/{vault}/git/claim", post(claim_writer))
}

/// The data dir of an instance whose vault entries are editable, and a valid vault id.
fn keys_home(state: &Shared, id: &str) -> Result<PathBuf, ApiError> {
    if !config::is_valid_id(id) {
        return Err(bad(
            "A vault id uses letters, digits, \".\", \"_\" or \"-\"",
        ));
    }
    let dir = vault_config(state)?.ok_or_else(not_editable)?.to_path_buf();
    let entries = config::raw_entries(&config::config_text(&dir).map_err(server_error)?)
        .map_err(server_error)?;
    if let Some(twin) = config::case_twin(entries.iter().map(|e| e.id.as_str()), id) {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            &format!("Vault id \"{id}\" differs from \"{twin}\" only by case: choose another id"),
        ));
    }
    Ok(dir)
}

async fn get_key(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    let dir = keys_home(&state, &id)?;
    let key = public_key(&dir, &id).ok_or_else(|| ApiError::not_found("No deploy key"))?;
    Ok(Json(json!({ "publicKey": key })))
}

/// Creates the vault's deploy key (or answers the one it has); `{ rotate: true }` replaces it
/// and answers the old public key too, to remove from GitHub.
async fn post_key(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let dir = keys_home(&state, &id)?;
    let rotate = optional_bool(&json_body(body)?, "rotate")?.unwrap_or(false);
    let previous = public_key(&dir, &id);
    if let (Some(key), false) = (&previous, rotate) {
        return Ok(Json(json!({ "publicKey": key })).into_response());
    }
    let key = create_key(&dir, &id).map_err(server_error)?;
    Ok(match previous {
        Some(old) => Json(json!({ "publicKey": key, "previousKey": old })).into_response(),
        None => (StatusCode::CREATED, Json(json!({ "publicKey": key }))).into_response(),
    })
}

async fn delete_key_route(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    let dir = keys_home(&state, &id)?;
    let deleted = delete_key(&dir, &id).map_err(|e| server_error(e.to_string()))?;
    Ok(Json(json!({ "deleted": deleted })))
}

fn host_git(state: &Shared) -> Result<PathBuf, ApiError> {
    state.git().map(Path::to_path_buf).ok_or_else(|| {
        ApiError::new(
            StatusCode::CONFLICT,
            "No git on PATH: install git to use a GitHub repository",
        )
    })
}

/// The repository URL of a body, and how to reach it (a key is needed over SSH).
fn reach(
    state: &Shared,
    dir: &Path,
    id: &str,
    body: &Value,
) -> Result<(String, RemoteEnv), ApiError> {
    let repo = parse_repo_url(str_field(body, "url")?).map_err(|e| bad(&e))?;
    if repo.ssh && !key_file(dir, id).is_file() {
        return Err(bad(
            "Create the deploy key first, and add it to the repository on GitHub",
        ));
    }
    let env = remote_env(dir, id, state.ssh(), repo.ssh).map_err(server_error)?;
    Ok((repo.url, env))
}

/// `{ branches, default }` of a repository (`{ url }`).
async fn branches(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let dir = keys_home(&state, &id)?;
    let (url, env) = reach(&state, &dir, &id, &json_body(body)?)?;
    let git = host_git(&state)?;
    let (branches, default) = list_branches(&git, &dir, &url, &env)
        .await
        .map_err(|e| bad(&e))?;
    Ok(Json(json!({ "branches": branches, "default": default })))
}

fn update_fields(body: &Value, current: Option<&GitRemote>) -> Result<(UpdateMode, u64), ApiError> {
    let update = match body.get("update") {
        None => current.map_or(UpdateMode::Auto, |r| r.update),
        Some(v) => v
            .as_str()
            .ok_or_else(|| bad("\"update\" must be auto or notify"))?
            .parse()
            .map_err(|e: String| bad(&e))?,
    };
    let interval = match body.get("intervalMinutes") {
        None => current.map_or(DEFAULT_INTERVAL_MINUTES, |r| r.interval_minutes),
        Some(v) => v
            .as_u64()
            .filter(|m| (1..=MAX_INTERVAL_MINUTES).contains(m))
            .ok_or_else(|| {
                bad(&format!(
                    "\"intervalMinutes\" must be 1 to {MAX_INTERVAL_MINUTES}"
                ))
            })?,
    };
    Ok((update, interval))
}

/// Clones a GitHub repository into a new vault: `{ url, branch, path, name?, update?,
/// intervalMinutes? }`. Snapshots are `sync` over SSH, `commit` over `https://`.
async fn clone_route(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let dir = keys_home(&state, &id)?;
    let body = json_body(body)?;
    let (url, env) = reach(&state, &dir, &id, &body)?;
    let branch = str_field(&body, "branch")?.trim().to_string();
    if !valid_branch(&branch) {
        return Err(bad("Choose a branch of the repository"));
    }
    let path = str_field(&body, "path")?.trim().to_string();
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
    let (update, interval_minutes) = update_fields(&body, None)?;
    let git = host_git(&state)?;
    let raw = RawEntry {
        id: id.clone(),
        name,
        path,
        git: if env.ssh_command.is_some() {
            GitMode::Sync
        } else {
            GitMode::Commit
        },
        ..Default::default()
    };
    let remote = GitRemote {
        url: url.clone(),
        branch: branch.clone(),
        update,
        interval_minutes,
    };
    // The new entry, checked like any vault edit before anything is written.
    let with_entry = |text: &str| -> Result<String, ApiError> {
        if config::raw_entries(text)
            .map_err(|e| bad(&e))?
            .iter()
            .any(|e| e.id == id)
        {
            return Err(ApiError::new(
                StatusCode::CONFLICT,
                "A vault with this id exists",
            ));
        }
        let text = config::with_vault(text, &raw).map_err(|e| bad(&e))?;
        config::with_remote(&text, &id, &remote).map_err(|e| bad(&e))
    };
    let target = {
        let _edit = state.config_edit();
        let text = with_entry(&config::config_text(&dir).map_err(server_error)?)?;
        let entries = config::parse_entries(&text, &dir).map_err(|e| bad(&e))?;
        config::check_roots(&entries, Some(&dir)).map_err(|e| bad(&e))?;
        entries
            .into_iter()
            .find(|e| e.id == id)
            .expect("just added")
            .path
    };
    clone(&git, &dir, &url, &branch, &target, &env)
        .await
        .map_err(|e| bad(&e))?;
    let added = {
        let _edit = state.config_edit();
        config::config_text(&dir)
            .map_err(server_error)
            .and_then(|text| with_entry(&text))
            .and_then(|text| apply(&state, &dir, &text, None))
    };
    if let Err(e) = added {
        let _ = std::fs::remove_dir_all(&target);
        return Err(e);
    }
    let mut entry = entry_json(&raw);
    entry["remote"] = json!(url);
    entry["branch"] = json!(branch);
    Ok((StatusCode::CREATED, Json(entry)).into_response())
}

/// Update mode and interval of a GitHub vault (`{ update?, intervalMinutes? }`).
async fn patch_git(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<Value>, ApiError> {
    let dir = keys_home(&state, &id)?;
    let body = json_body(body)?;
    let _edit = state.config_edit();
    let text = config::config_text(&dir).map_err(server_error)?;
    let current = config::parse_entries(&text, &dir)
        .map_err(server_error)?
        .into_iter()
        .find(|e| e.id == id)
        .ok_or_else(|| ApiError::not_found("Unknown vault"))?
        .remote
        .ok_or_else(|| bad("This vault has no GitHub repository"))?;
    let (update, interval_minutes) = update_fields(&body, Some(&current))?;
    let remote = GitRemote {
        update,
        interval_minutes,
        ..current
    };
    let text = config::with_remote(&text, &id, &remote).map_err(|e| bad(&e))?;
    apply(&state, &dir, &text, None)?;
    Ok(Json(
        json!({ "update": update, "intervalMinutes": interval_minutes }),
    ))
}

/// `{ remote: null }` (with `snapshot` for a Git `sync` vault), or the GitHub side of a vault:
/// its URL, the snapshot status (with `remote`: branch, update, last fetch, commits behind, a
/// refused push) and its public key.
async fn git_status(
    State(state): State<Shared>,
    UrlPath(vault): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    let status = snapshotter(&state, &vault)?.status();
    Ok(Json(describe(&state, &vault, &status)))
}

fn describe(state: &Shared, vault: &str, status: &crate::snapshot::Status) -> Value {
    let url = state
        .vault_entries()
        .into_iter()
        .find(|e| e.id == vault)
        .and_then(|e| e.remote)
        .map(|r| r.url);
    let Some(url) = url else {
        // A Git `sync` vault has a branch writer too (ADR-034 § 5): its owners see it and claim.
        return match status.mode == GitMode::Sync || status.writer.is_some() {
            true => json!({ "remote": null, "snapshot": status }),
            false => json!({ "remote": null }),
        };
    };
    let key = state.data_dir().and_then(|dir| public_key(dir, vault));
    json!({ "remote": url, "snapshot": status, "publicKey": key })
}

/// "Check now": fetch (and, in `auto` mode, rebase and push) at once; a push refused before is
/// tried again.
async fn check_now(
    State(state): State<Shared>,
    UrlPath(vault): UrlPath<String>,
) -> Result<Response, ApiError> {
    let snapshot = snapshotter(&state, &vault)?;
    if let Err(wait) = snapshot.manual_slot(Manual::Check) {
        return Ok(too_soon(wait));
    }
    let status = snapshot.check_now().await;
    Ok(Json(describe(&state, &vault, &status)).into_response())
}

/// "Apply" (`notify` mode): rebase on the fetched commits, then push.
async fn apply_update(
    State(state): State<Shared>,
    UrlPath(vault): UrlPath<String>,
) -> Result<Response, ApiError> {
    let snapshot = snapshotter(&state, &vault)?;
    if let Err(wait) = snapshot.manual_slot(Manual::Apply) {
        return Ok(too_soon(wait));
    }
    let status = snapshot.apply().await;
    Ok(Json(describe(&state, &vault, &status)).into_response())
}

/// "Claim writer" (ADR-034 § 5): commit and push the writer marker naming this instance (409
/// when the vault's snapshots do not push). The answer's `snapshot.status` says how it went:
/// `clean`, or `diverged` when another instance claimed first.
async fn claim_writer(
    State(state): State<Shared>,
    UrlPath(vault): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    let snapshot = snapshotter(&state, &vault)?;
    let label = crate::remote::hostname(100).await.unwrap_or_default();
    let since = crate::agent::iso(crate::auth::unix_now());
    let status = snapshot
        .claim(&label, &since)
        .await
        .map_err(|e| ApiError::new(StatusCode::CONFLICT, e))?;
    Ok(Json(describe(&state, &vault, &status)))
}

/// 429 with `Retry-After` (whole seconds, at least 1).
pub(crate) fn too_soon(wait: Duration) -> Response {
    let seconds = wait.as_secs() + 1;
    (
        StatusCode::TOO_MANY_REQUESTS,
        [(header::RETRY_AFTER, seconds.to_string())],
        Json(json!({ "error": "Asked a moment ago: try again shortly", "retryAfter": seconds })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_github_urls_pass() {
        for (input, url, ssh) in [
            (
                "https://github.com/o/r",
                "https://github.com/o/r.git",
                false,
            ),
            (
                "https://github.com/o/r.git/",
                "https://github.com/o/r.git",
                false,
            ),
            (
                "git@github.com:o-x/r_y.z.git",
                "git@github.com:o-x/r_y.z.git",
                true,
            ),
            ("ssh://git@github.com/o/r", "git@github.com:o/r.git", true),
            (" git@github.com:o/r ", "git@github.com:o/r.git", true),
        ] {
            assert_eq!(
                parse_repo_url(input),
                Ok(RepoUrl {
                    url: url.into(),
                    ssh
                }),
                "{input}"
            );
        }
        for input in [
            "",
            "file:///srv/repo.git",
            "/srv/repo.git",
            "../repo",
            "ext::sh -c touch% /tmp/x",
            "http://github.com/o/r",
            "https://user:token@github.com/o/r",
            "https://github.com:443/o/r",
            "https://gitlab.com/o/r",
            "https://github.com.evil.example/o/r",
            "git@github.com:o/r/x",
            "git@github.com:-o/r",
            "git@github.com:o/..",
            "https://github.com/o/r?x=1",
            "git@evil.example:o/r.git",
            "github.com:o/r",
        ] {
            assert!(parse_repo_url(input).is_err(), "{input}");
        }
    }

    #[test]
    fn branch_names() {
        for b in ["main", "release/1.2", "feat-x_y"] {
            assert!(valid_branch(b), "{b}");
        }
        for b in [
            "",
            "-x",
            "--upload-pack=x",
            "a..b",
            "a//b",
            "/a",
            "a/",
            "x.lock",
            "a b",
            "a@{1}",
            "a~1",
        ] {
            assert!(!valid_branch(b), "{b}");
        }
    }

    #[test]
    fn ls_remote_output() {
        let out = "ref: refs/heads/main\tHEAD\n1111\tHEAD\n2222\trefs/heads/main\n3333\trefs/heads/dev\n4444\trefs/heads/-bad\n";
        assert_eq!(
            parse_ls_remote(out),
            (vec!["dev".into(), "main".into()], Some("main".into()))
        );
        // A default branch is preselected: one that fails `valid_branch` is no default.
        let odd = "ref: refs/heads/--upload-pack=x\tHEAD\n2222\trefs/heads/main\n";
        assert_eq!(parse_ls_remote(odd), (vec!["main".into()], None));
    }

    #[test]
    fn filter_attributes() {
        assert!(declares_filter(
            "*.psd filter=lfs diff=lfs merge=lfs -text\n"
        ));
        assert!(declares_filter("[attr]big filter=lfs\n"));
        assert!(!declares_filter(
            "# *.bin filter=lfs\n*.md text eol=lf\n*.bin -filter\n"
        ));
    }

    #[test]
    fn shell_quoting() {
        assert_eq!(shell_quote("/a b/c"), "'/a b/c'");
        assert_eq!(shell_quote("it's"), r"'it'\''s'");
    }

    #[test]
    fn openssh_key_pair() {
        let (private, public) = openssh_ed25519(&[7u8; 32], 0x01020304, "fluffmind-x");
        assert!(
            public.starts_with("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI"),
            "{public}"
        );
        assert!(public.ends_with(" fluffmind-x"));
        assert!(private.starts_with("-----BEGIN OPENSSH PRIVATE KEY-----\n"));
        assert!(private.lines().all(|l| l.len() <= 70));
        // ssh-keygen reads the private key back to the same public key, when installed.
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("key");
        crate::fsio::write_private(&file, private.as_bytes()).unwrap();
        if let Ok(out) = std::process::Command::new("ssh-keygen")
            .args(["-y", "-f"])
            .arg(&file)
            .output()
        {
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            let derived = String::from_utf8_lossy(&out.stdout);
            assert_eq!(
                derived.split_whitespace().take(2).collect::<Vec<_>>(),
                public.split_whitespace().take(2).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn keys_are_owner_only_and_rotate() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(public_key(dir.path(), "v"), None);
        let first = create_key(dir.path(), "v").unwrap();
        assert_eq!(public_key(dir.path(), "v").as_deref(), Some(first.as_str()));
        let second = create_key(dir.path(), "v").unwrap();
        assert_ne!(first, second);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(key_file(dir.path(), "v"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        assert!(delete_key(dir.path(), "v").unwrap());
        assert!(!delete_key(dir.path(), "v").unwrap());
    }
}
