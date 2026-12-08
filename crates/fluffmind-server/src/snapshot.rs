//! Optional per-vault Git snapshot (PLAN-043 R3, ADR-021 §4). Shells out to the host `git`
//! (ADR-003, amended); a save never waits for it.
//!
//! - `off` (default) never spawns `git`.
//! - `commit` commits the vault's own subtree `idle` after the last save through the API,
//!   or at once on "Snapshot now".
//! - `sync` then fetches `origin`, rebases on `origin/<branch>` and pushes. A rebase
//!   conflict or a rejected push keeps the local commit and reports `diverged`; no file is
//!   overwritten. Only for a vault that is its repository's top level.
//!
//! No `git` on `PATH` → `unavailable`. Never `git init` unless the entry sets
//! `git_init = true`, and only when the folder is outside any work tree; a probe error
//! counts as "inside" (fail closed). A vault inside an enclosing repository commits only
//! its own subtree and is never rebased or pushed. A container that mounts only the vault
//! cannot see a parent `.git`, so that folder looks like a plain one and is not
//! initialized either. No repository hook or fsmonitor ever runs, and a repository whose
//! own config sets any key outside a short allowlist is refused before any git action.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::str::FromStr;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GitMode {
    #[default]
    Off,
    Commit,
    Sync,
}

impl FromStr for GitMode {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "off" => Ok(Self::Off),
            "commit" => Ok(Self::Commit),
            "sync" => Ok(Self::Sync),
            _ => Err(format!("git must be off, commit or sync, not \"{s}\"")),
        }
    }
}

/// What a GitHub vault does with new commits on its branch (owner decision 2026-12-08).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateMode {
    /// Rebase local snapshots on them when nothing conflicts (else `diverged`).
    #[default]
    Auto,
    /// Fetch only: the UI offers "Apply" (`Snapshotter::apply`).
    Notify,
}

impl FromStr for UpdateMode {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "auto" => Ok(Self::Auto),
            "notify" => Ok(Self::Notify),
            _ => Err(format!("update must be auto or notify, not \"{s}\"")),
        }
    }
}

/// The remote side of a GitHub vault (`github.rs`): its branch, how updates apply, how often
/// it fetches, and how git reaches it.
#[derive(Clone, Debug)]
pub struct Remote {
    pub branch: String,
    pub update: UpdateMode,
    pub interval: Duration,
    pub env: RemoteEnv,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteStatus {
    pub branch: String,
    pub update: UpdateMode,
    pub interval_minutes: u64,
    /// Unix seconds of the last successful fetch.
    pub last_fetch: Option<u64>,
    /// Commits on the remote branch not applied yet (`notify` mode).
    pub behind: u64,
    /// The remote refused a push for lack of write access: snapshots only commit until a
    /// manual check finds write access again.
    pub push_refused: bool,
}

/// Idle time after the last save before a snapshot runs (PRD-043: 2 min).
pub const DEFAULT_IDLE: Duration = Duration::from_secs(120);
/// Bounds a hung remote or credential prompt; the vault write lock may be held meanwhile.
const GIT_TIMEOUT: Duration = Duration::from_secs(60);
const COMMIT_MESSAGE: &str = "fluffmind snapshot";

/// Removed from every `git` child's environment, with every `GIT_CONFIG*` variable.
const INHERITED_GIT_ENV: &[&str] = &[
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
];

/// The only repository-local config keys a snapshot accepts (lowercase, as
/// `git config --name-only --list` prints them); see `allowed_config_key`.
/// `core.autocrlf` is allowed: it only converts line endings and runs nothing, and Windows
/// clones often set it.
const ALLOWED_CONFIG: &[&str] = &[
    "core.repositoryformatversion",
    "core.filemode",
    "core.bare",
    "core.logallrefupdates",
    "core.ignorecase",
    "core.precomposeunicode",
    "core.symlinks",
    "core.autocrlf",
    "user.name",
    "user.email",
];

/// Anything else in a vault's `.git/config` could make git run a command (filters,
/// `gpg.program`, credential helpers, `core.sshCommand`, `include.path`…): refused.
fn allowed_config_key(key: &str) -> bool {
    if ALLOWED_CONFIG.contains(&key) {
        return true;
    }
    // `remote.<name>.url|fetch`, `branch.<name>.remote|merge` (the name may hold dots).
    let Some((section, rest)) = key.split_once('.') else {
        return false;
    };
    let Some((_, name)) = rest.rsplit_once('.') else {
        return false;
    };
    matches!(
        (section, name),
        ("remote", "url" | "fetch") | ("branch", "remote" | "merge")
    )
}

/// First `git` on `PATH`. A file lookup: no process is spawned.
pub fn find_git() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) {
        &["git.exe", "git.cmd"]
    } else {
        &["git"]
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|path| path.is_file())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Status {
    pub mode: GitMode,
    /// `off`, `unavailable`, `clean`, `pending`, `diverged` or `error`.
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// A GitHub vault's remote side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote: Option<RemoteStatus>,
}

/// `("diverged" | "error", message)` of the last snapshot.
type Problem = (&'static str, String);

fn error(message: impl Into<String>) -> Problem {
    ("error", redact(&message.into()))
}

/// A remote URL in Git's stderr may carry `user:token@`; the status is shown in the UI.
fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let (head, tail) = rest.split_at(at + 3);
        out.push_str(head);
        let end = tail
            .find(|c: char| c == '/' || c.is_whitespace() || c == '\'')
            .unwrap_or(tail.len());
        match tail[..end].rfind('@') {
            Some(cred) => {
                out.push_str("***");
                rest = &tail[cred..];
            }
            None => rest = tail,
        }
    }
    out.push_str(rest);
    out
}

#[derive(Default)]
struct State {
    /// Saves seen, and saves the last finished snapshot covered.
    saves: u64,
    covered: u64,
    problem: Option<Problem>,
    last_fetch: Option<u64>,
    behind: u64,
    push_refused: bool,
}

pub struct Snapshotter {
    mode: GitMode,
    git: Option<PathBuf>,
    git_init: bool,
    dir: PathBuf,
    idle: Duration,
    /// The vault's write lock: a commit or rebase never interleaves with a save.
    writes: Arc<Mutex<()>>,
    state: StdMutex<State>,
    /// One snapshot at a time per vault.
    running: Mutex<()>,
    /// A GitHub vault (`with_remote`).
    remote: Option<Remote>,
    /// Called after remote commits landed in the vault folder (the index and the UI refresh).
    on_change: Option<Box<dyn Fn() + Send + Sync>>,
}

/// A push refused for lack of write access (a read-only deploy key, an `https://` remote
/// without credentials), as opposed to a remote that moved on.
fn no_write_access(stderr: &str) -> bool {
    let e = stderr.to_ascii_lowercase();
    [
        "read only",
        "read-only",
        "permission to",
        "could not read username",
        "terminal prompts disabled",
        "authentication failed",
        "403",
    ]
    .iter()
    .any(|s| e.contains(s))
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Snapshotter {
    pub fn new(
        mode: GitMode,
        git: Option<PathBuf>,
        git_init: bool,
        dir: PathBuf,
        idle: Duration,
        writes: Arc<Mutex<()>>,
    ) -> Self {
        Self {
            mode,
            git,
            git_init,
            dir,
            idle,
            writes,
            state: StdMutex::default(),
            running: Mutex::new(()),
            remote: None,
            on_change: None,
        }
    }

    /// A GitHub vault: every snapshot also fetches its branch (`sync` also pushes), and
    /// `start_updates` checks it every `remote.interval`.
    pub fn with_remote(mut self, remote: Remote, on_change: Box<dyn Fn() + Send + Sync>) -> Self {
        self.remote = Some(remote);
        self.on_change = Some(on_change);
        self
    }

    /// Fetches a GitHub vault's branch every `interval` while this snapshotter lives (a
    /// vault edit replaces it, and the task ends with it). Needs a Tokio runtime.
    pub fn start_updates(self: &Arc<Self>) {
        let (Some(remote), Some(_)) = (&self.remote, self.active_git()) else {
            return;
        };
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let interval = remote.interval;
        let this = Arc::downgrade(self);
        runtime.spawn(async move {
            loop {
                tokio::time::sleep(interval).await;
                let Some(this) = this.upgrade() else {
                    break;
                };
                this.run().await;
            }
        });
    }

    fn active_git(&self) -> Option<&Path> {
        if self.mode == GitMode::Off {
            return None;
        }
        self.git.as_deref()
    }

    /// A save went through the API: snapshot once `idle` passes without another one.
    pub fn touched(self: &Arc<Self>) {
        if self.active_git().is_none() {
            return;
        }
        let save = {
            let mut state = self.state.lock().unwrap();
            state.saves += 1;
            state.saves
        };
        let this = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(this.idle).await;
            let due = {
                let state = this.state.lock().unwrap();
                state.saves == save && state.covered < save
            };
            if due {
                this.run().await;
            }
        });
    }

    pub fn status(&self) -> Status {
        let state = self.state.lock().unwrap();
        let (status, message) = match (self.mode, &self.git) {
            (GitMode::Off, _) => ("off", None),
            (_, None) => (
                "unavailable",
                Some("No git on PATH: snapshots are off, saves still work".into()),
            ),
            _ => match &state.problem {
                Some((kind, message)) => (*kind, Some(message.clone())),
                None if state.saves > state.covered => ("pending", None),
                None => ("clean", None),
            },
        };
        let remote = self.remote.as_ref().map(|r| RemoteStatus {
            branch: r.branch.clone(),
            update: r.update,
            interval_minutes: r.interval.as_secs() / 60,
            last_fetch: state.last_fetch,
            behind: state.behind,
            push_refused: state.push_refused,
        });
        // A refused push falls back to commit only (owner decision 2026-12-08).
        let mode = match self.mode {
            GitMode::Sync if state.push_refused => GitMode::Commit,
            mode => mode,
        };
        Status {
            mode,
            status,
            message,
            remote,
        }
    }

    /// "Snapshot now", the debounce timer and a GitHub vault's periodic check.
    pub async fn run(&self) -> Status {
        self.run_with(false).await
    }

    /// "Check now" of a GitHub vault: also tries a push again after one was refused.
    pub async fn check_now(&self) -> Status {
        self.state.lock().unwrap().push_refused = false;
        self.run_with(false).await
    }

    /// "Apply" of a GitHub vault in `notify` mode: rebases on the fetched commits.
    pub async fn apply(&self) -> Status {
        self.run_with(true).await
    }

    async fn run_with(&self, apply: bool) -> Status {
        let Some(git) = self.active_git() else {
            return self.status();
        };
        let _one = self.running.lock().await;
        let seen = self.state.lock().unwrap().saves;
        let result = self.snapshot(git, apply).await;
        {
            let mut state = self.state.lock().unwrap();
            state.covered = state.covered.max(seen);
            state.problem = result.err();
        }
        self.status()
    }

    async fn snapshot(&self, git: &Path, apply: bool) -> Result<(), Problem> {
        let identity = {
            let _writes = self.writes.lock().await;
            self.ensure_repo(git).await?;
            self.check_config(git).await?;
            let identity = self.identity(git).await;
            let dirty = self
                .git(git, &["status", "--porcelain", "--", "."])
                .await
                .map_err(error)?;
            if !dirty.trim().is_empty() {
                self.git(git, &["add", "-A", "--", "."])
                    .await
                    .map_err(error)?;
                // A pathspec commits only this subtree, never what else is staged in an
                // enclosing repository.
                let commit = [
                    "commit",
                    "-q",
                    "--no-verify",
                    "-m",
                    COMMIT_MESSAGE,
                    "--",
                    ".",
                ];
                self.git(git, &[&identity[..], &commit[..]].concat())
                    .await
                    .map_err(error)?;
            }
            identity
        };
        // A GitHub vault fetches in `commit` mode too (it only skips the push).
        if self.mode == GitMode::Sync || self.remote.is_some() {
            self.ensure_repo_root(git).await?;
            self.sync(git, &identity, apply).await?;
        }
        Ok(())
    }

    /// `sync` rebases and pushes the whole repository: refused when the vault is only a
    /// subfolder of it (the subtree commit above still ran).
    async fn ensure_repo_root(&self, git: &Path) -> Result<(), Problem> {
        let top = self
            .git(git, &["rev-parse", "--show-toplevel"])
            .await
            .map_err(error)?;
        let same = match (
            std::fs::canonicalize(top.trim()),
            std::fs::canonicalize(&self.dir),
        ) {
            (Ok(top), Ok(dir)) => top == dir,
            _ => false,
        };
        if same {
            return Ok(());
        }
        Err(error(format!(
            "git = \"sync\" needs the vault folder to be the repository's top level ({}): committed locally, nothing rebased or pushed; use git = \"commit\"",
            top.trim()
        )))
    }

    /// Fail closed: only Git's "not a git repository" answer means "outside a work tree".
    async fn ensure_repo(&self, git: &Path) -> Result<(), Problem> {
        match self.git(git, &["rev-parse", "--is-inside-work-tree"]).await {
            Ok(out) if out.trim() == "true" => Ok(()),
            Ok(out) => Err(error(format!("Not a Git work tree ({})", out.trim()))),
            Err(e) if e.to_ascii_lowercase().contains("not a git repository") => {
                if !self.git_init {
                    return Err(error(
                        "Not a Git repository: set git_init = true on this vault to create one",
                    ));
                }
                self.git(git, &["init", "-q"])
                    .await
                    .map(drop)
                    .map_err(error)
            }
            Err(e) => Err(error(format!(
                "Git work-tree probe failed, snapshot skipped: {e}"
            ))),
        }
    }

    /// Refuses the snapshot, before any add, commit or network call, when the repository's
    /// own config has a key outside `ALLOWED_CONFIG`.
    async fn check_config(&self, git: &Path) -> Result<(), Problem> {
        let keys = self
            .git(git, &["config", "--local", "--name-only", "--list"])
            .await
            .map_err(error)?;
        match keys.lines().find(|key| !allowed_config_key(key.trim())) {
            Some(key) => Err(error(format!(
                "Snapshot refused: the repository config sets \"{}\", which Fluffmind does not allow (it could run a command); remove it or use git = \"off\"",
                key.trim()
            ))),
            None => Ok(()),
        }
    }

    /// `-c user.*` only for what the repo and the host leave unset: never override theirs.
    async fn identity(&self, git: &Path) -> Vec<&'static str> {
        let set = self
            .git(git, &["config", "--get-regexp", r"^user\.(name|email)$"])
            .await
            .unwrap_or_default();
        let mut args = Vec::new();
        if !set.lines().any(|l| l.starts_with("user.name ")) {
            args.extend(["-c", "user.name=Fluffmind"]);
        }
        if !set.lines().any(|l| l.starts_with("user.email ")) {
            args.extend(["-c", "user.email=fluffmind@localhost"]);
        }
        args
    }

    /// Fetch, rebase on `origin/<branch>`, push (`sync` only). A GitHub vault rebases only
    /// when its branch has new commits, and in `notify` mode only on `apply`.
    async fn sync(&self, git: &Path, identity: &[&str], apply: bool) -> Result<(), Problem> {
        let branch = match &self.remote {
            Some(remote) => remote.branch.clone(),
            None => self
                .git(git, &["symbolic-ref", "--short", "HEAD"])
                .await
                .map_err(|e| error(format!("No branch checked out: {e}")))?
                .trim()
                .to_string(),
        };
        self.git(git, &["fetch", "-q", "origin"])
            .await
            .map_err(error)?;
        if self.remote.is_some() {
            self.state.lock().unwrap().last_fetch = Some(unix_now());
        }
        let upstream = format!("refs/remotes/origin/{branch}");
        // An empty remote has no branch yet: nothing to rebase on.
        if self
            .git(git, &["rev-parse", "--verify", "-q", &upstream])
            .await
            .is_ok()
        {
            let behind = match &self.remote {
                Some(_) => self
                    .git(git, &["rev-list", "--count", &format!("HEAD..{upstream}")])
                    .await
                    .map_err(error)?
                    .trim()
                    .parse::<u64>()
                    .unwrap_or(0),
                // Not counted: rebase as R3 always did.
                None => 1,
            };
            let notify = self
                .remote
                .as_ref()
                .is_some_and(|r| r.update == UpdateMode::Notify);
            if behind > 0 && notify && !apply {
                // Neither rebased nor pushed: the remote would refuse it until "Apply".
                self.state.lock().unwrap().behind = behind;
                return Ok(());
            }
            if behind > 0 {
                let _writes = self.writes.lock().await;
                let rebase = ["rebase", "-q", "--no-autostash", upstream.as_str()];
                if let Err(e) = self.git(git, &[identity, &rebase[..]].concat()).await {
                    // A conflict leaves a rebase to abort; a refused start (dirty tree) does not.
                    return Err(if self.git(git, &["rebase", "--abort"]).await.is_ok() {
                        (
                            "diverged",
                            "Local and remote changes conflict: local commits kept, resolve by hand, then snapshot again".into(),
                        )
                    } else {
                        error(format!("Rebase failed: {e}"))
                    });
                }
                if let (Some(_), Some(on_change)) = (&self.remote, &self.on_change) {
                    on_change();
                }
            }
        }
        self.state.lock().unwrap().behind = 0;
        if self.mode != GitMode::Sync || self.state.lock().unwrap().push_refused {
            return Ok(());
        }
        let refspec = format!("HEAD:refs/heads/{branch}");
        match self.git(git, &["push", "origin", &refspec]).await {
            Ok(_) => Ok(()),
            Err(e) if e.contains("[rejected]") => Err((
                "diverged",
                "Push rejected: the remote moved on, local commits kept".into(),
            )),
            Err(e) if self.remote.is_some() && no_write_access(&e) => {
                self.state.lock().unwrap().push_refused = true;
                Ok(())
            }
            Err(e) => Err(error(e)),
        }
    }

    /// stdout, or stderr as the error.
    async fn git(&self, git: &Path, args: &[&str]) -> Result<String, String> {
        let remote = self.remote.as_ref().map(|r| &r.env);
        run_git(git, &self.dir, args, remote, GIT_TIMEOUT).await
    }
}

/// How a GitHub vault (`github.rs`) reaches its remote: the per-vault `GIT_SSH_COMMAND`
/// (deploy key, pinned host keys), or none for a public `https://` one.
#[derive(Clone, Debug, Default)]
pub struct RemoteEnv {
    pub ssh_command: Option<String>,
}

/// A `git` child with every hardening of a snapshot: hooks, fsmonitor and `ext::` remotes off,
/// no inherited repository or config variable, no system config, never a prompt. With
/// `remote` (a GitHub vault) also: https and ssh transports only (never `file://`), no global
/// config either (no filter driver, credential helper or `insteadOf` of the host's user), no
/// submodule, and only the vault's own `GIT_SSH_COMMAND`.
pub(crate) fn git_command(
    git: &Path,
    dir: &Path,
    args: &[&str],
    remote: Option<&RemoteEnv>,
) -> tokio::process::Command {
    let mut command = tokio::process::Command::new(git);
    command
        // Hooks, fsmonitor and `ext::` remotes (a URL that runs a command) are off for
        // every call; any other repo config that could run a command makes
        // `check_config` refuse the snapshot first.
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "protocol.ext.allow=never",
        ]);
    if remote.is_some() {
        command.args([
            "-c",
            "protocol.allow=never",
            "-c",
            "protocol.https.allow=always",
            "-c",
            "protocol.ssh.allow=always",
            "-c",
            "protocol.file.allow=never",
            "-c",
            "credential.helper=",
            "-c",
            "submodule.recurse=false",
            "-c",
            "fetch.recurseSubmodules=false",
        ]);
    }
    command
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .kill_on_drop(true)
        // English messages for the probe; never prompt.
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0");
    // Nothing inherited may point git at another repository, object store or config.
    for (key, _) in std::env::vars_os() {
        let key_str = key.to_string_lossy();
        if key_str.starts_with("GIT_CONFIG") || INHERITED_GIT_ENV.contains(&key_str.as_ref()) {
            command.env_remove(&key);
        }
    }
    // No system config (set after the strip above, which also drops an inherited one).
    command.env("GIT_CONFIG_NOSYSTEM", "1");
    match remote {
        Some(remote) => {
            command
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env_remove("GIT_SSH")
                .env_remove("GIT_ASKPASS")
                .env_remove("SSH_ASKPASS");
            match &remote.ssh_command {
                Some(ssh) => command.env("GIT_SSH_COMMAND", ssh),
                None => command.env_remove("GIT_SSH_COMMAND"),
            };
        }
        // An SSH passphrase or host-key prompt fails at once instead of at the timeout.
        None if std::env::var_os("GIT_SSH_COMMAND").is_none()
            && std::env::var_os("GIT_SSH").is_none() =>
        {
            command.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
        }
        None => {}
    }
    command
}

/// Runs `git_command`: stdout, or stderr as the error.
pub(crate) async fn run_git(
    git: &Path,
    dir: &Path,
    args: &[&str],
    remote: Option<&RemoteEnv>,
    timeout: Duration,
) -> Result<String, String> {
    let mut command = git_command(git, dir, args, remote);
    let output = match tokio::time::timeout(timeout, command.output()).await {
        Ok(Ok(output)) => output,
        Ok(Err(e)) => return Err(format!("git {}: {e}", args[0])),
        Err(_) => return Err(format!("git {} timed out", args[0])),
    };
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    Err(if stderr.is_empty() {
        format!("git {} failed ({})", args[0], output.status)
    } else {
        stderr
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_git_modes() {
        assert_eq!("off".parse(), Ok(GitMode::Off));
        assert_eq!("commit".parse(), Ok(GitMode::Commit));
        assert_eq!("sync".parse(), Ok(GitMode::Sync));
        assert!("live".parse::<GitMode>().is_err());
    }

    #[test]
    fn config_allowlist() {
        for key in [
            "core.autocrlf",
            "user.email",
            "remote.origin.url",
            "remote.my.mirror.fetch",
            "branch.feature/x.merge",
        ] {
            assert!(allowed_config_key(key), "{key}");
        }
        for key in [
            "core.sshcommand",
            "core.fsmonitor",
            "core.hookspath",
            "gpg.program",
            "commit.gpgsign",
            "credential.helper",
            "include.path",
            "filter.lfs.clean",
            "remote.origin.uploadpack",
            "remote.origin.pushurl",
            "remote.url",
            "user",
        ] {
            assert!(!allowed_config_key(key), "{key}");
        }
    }

    #[test]
    fn redacts_credentials_in_urls() {
        assert_eq!(
            redact("fatal: unable to access 'https://user:tok@example.com/r.git/': 403"),
            "fatal: unable to access 'https://***@example.com/r.git/': 403"
        );
        assert_eq!(
            redact("ssh://git@host/x and https://h/y"),
            "ssh://***@host/x and https://h/y"
        );
        assert_eq!(redact("no url"), "no url");
    }
}
