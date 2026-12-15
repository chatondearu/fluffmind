//! Optional per-vault Git snapshot (PLAN-043 R3, ADR-021 §4). Shells out to the host `git`
//! (ADR-003, amended); a save never waits for it.
//!
//! - `off` (default) never spawns `git`.
//! - `commit` commits the vault's own subtree `idle` after the last save through the API,
//!   or at once on "Snapshot now".
//! - `sync` then fetches `origin`, rebases on `origin/<branch>` and pushes. A rebase
//!   conflict or a rejected push keeps the local commit and reports `diverged`; no file is
//!   overwritten. Only for a vault that is its repository's top level. A writer marker on the
//!   branch naming another instance (`writer.rs`, ADR-034 § 5) stops the push:
//!   `foreign-writer`, commits stay local until an owner claims the writer here (`claim`).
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

use crate::writer::{listed_blob_size, Marker, MARKER, MAX_MARKER_BYTES};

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
    /// Least time between two "Check now" (or two "Apply"): `DEFAULT_MANUAL_GAP`.
    pub manual_gap: Duration,
    /// The most bytes and files its tracked tree may reach through uploads (ADR-026 § 7):
    /// `MAX_TREE_BYTES`, `MAX_TREE_FILES`.
    pub tree_caps: (u64, u64),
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
/// A GitHub vault's fetch may download up to `MAX_DOWNLOAD_BYTES`: more time than a local call.
const FETCH_TIMEOUT: Duration = Duration::from_secs(10 * 60);
const COMMIT_MESSAGE: &str = "fluffmind snapshot";
/// The commit of a "Claim writer": the marker alone.
const CLAIM_MESSAGE: &str = "fluffmind: claim writer";
/// The core's temp files (`fsio::temp_path`, an upload being streamed outside the write lock)
/// never make the vault look dirty nor get committed (ADR-026 § 7).
const EXCLUDE_TEMP: &str = ":(exclude,glob)**/.fluffmind-*.tmp";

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
    /// `off`, `unavailable`, `clean`, `pending`, `diverged`, `foreign-writer` or `error`.
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// A GitHub vault's remote side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remote: Option<RemoteStatus>,
    /// The writer marker of the branch at the last fetch (ADR-034 § 5); none = no marker.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub writer: Option<Writer>,
}

/// A branch's writer marker as seen by this instance: `ours` when it names this instance; an
/// unreadable one has an empty `instance` (and is never ours).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Writer {
    pub instance: String,
    pub label: String,
    pub since: String,
    pub ours: bool,
}

/// What a sync does with its push: the usual one (stopped by another writer), none (a claim
/// catching up first), or a claim's (past another writer's marker).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Push {
    Usual,
    Never,
    Claim,
}

/// `("diverged" | "foreign-writer" | "error", message)` of the last snapshot.
type Problem = (&'static str, String);

fn foreign_writer(writer: &Writer) -> Problem {
    let message = match writer.instance.is_empty() {
        true => format!("The branch's writer marker ({MARKER}) does not read: commits stay local; Claim writer here to replace it"),
        false => format!(
            "{} is this branch's writer (since {}): commits stay local; Claim writer here to take over",
            if writer.label.is_empty() { "Another instance" } else { &writer.label },
            writer.since
        ),
    };
    ("foreign-writer", message)
}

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
    writer: Option<Writer>,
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
    /// The last "Check now" and "Apply" (`manual_slot`).
    manual: StdMutex<[Option<std::time::Instant>; 2]>,
    /// A GitHub vault's tracked tree, for the upload cap (`tree_room`).
    tree: Mutex<Tree>,
    /// This data dir's instance id: a writer marker naming it lets this instance push.
    instance: Option<String>,
}

/// `(bytes, files)` of `HEAD`, counted once per commit, and the uploads since (path → size).
#[derive(Default)]
struct Tree {
    head: Option<(u64, u64)>,
    uploaded: std::collections::BTreeMap<String, u64>,
}

/// The manual actions of a GitHub vault, each rate-limited on its own.
#[derive(Clone, Copy, Debug)]
pub enum Manual {
    Check = 0,
    Apply = 1,
}

/// Least time between two "Check now" (or two "Apply") of one GitHub vault.
pub const DEFAULT_MANUAL_GAP: Duration = Duration::from_secs(10);
/// The longest wait between two periodic checks that keep failing.
const MAX_BACKOFF: Duration = Duration::from_secs(6 * 60 * 60);

/// The wait before the next periodic check: the interval, doubled after each failure in a row
/// (a remote that refuses or a conflict that waits for a person), up to `MAX_BACKOFF` (never
/// below the interval itself).
pub(crate) fn backoff(interval: Duration, failures: u32) -> Duration {
    interval
        .saturating_mul(1 << failures.min(16))
        .min(MAX_BACKOFF.max(interval))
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
            manual: StdMutex::default(),
            tree: Mutex::default(),
            instance: None,
        }
    }

    /// The instance a writer marker must name for this one to push (`None`: never).
    pub fn with_instance(mut self, instance: Option<String>) -> Self {
        self.instance = instance;
        self
    }

    /// Uploads count against the tree cap (`tree_room`) only on a GitHub vault whose snapshots
    /// run: nothing else grows a tracked tree.
    fn counts_tree(&self) -> bool {
        self.remote.is_some() && self.active_git().is_some()
    }

    /// Whether a new file of `size` bytes keeps a GitHub vault's tracked tree within its caps
    /// (ADR-026 § 7: `HEAD`, plus the files uploaded since the last commit, plus this one).
    /// Always true for another vault, or when snapshots are off. An upload checks it, places
    /// its file and records it (`tree_uploaded`) under the vault's write lock, so neither
    /// another upload nor the commit that drops the count comes between.
    pub async fn tree_room(&self, size: u64) -> Result<bool, String> {
        let (Some(remote), Some(git)) = (&self.remote, self.active_git()) else {
            return Ok(true);
        };
        let mut tree = self.tree.lock().await;
        let head = match tree.head {
            Some(head) => head,
            None => {
                // No commit yet: nothing tracked.
                let head = match self
                    .git(git, &["rev-parse", "--verify", "-q", "HEAD"])
                    .await
                {
                    Ok(_) => {
                        tree_totals(
                            git,
                            &self.dir,
                            "HEAD",
                            Some(&remote.env),
                            u64::MAX,
                            u64::MAX,
                        )
                        .await?
                    }
                    Err(_) => (0, 0),
                };
                *tree.head.insert(head)
            }
        };
        let bytes = head.0 + tree.uploaded.values().sum::<u64>() + size;
        let files = head.1 + tree.uploaded.len() as u64 + 1;
        let (max_bytes, max_files) = remote.tree_caps;
        Ok(bytes <= max_bytes && files <= max_files)
    }

    /// An upload placed at `path`: counted by `tree_room` until the next commit.
    pub async fn tree_uploaded(&self, path: &str, size: u64) {
        if self.counts_tree() {
            self.tree
                .lock()
                .await
                .uploaded
                .insert(path.to_string(), size);
        }
    }

    /// An attachment deleted at `path`: an upload not committed yet no longer counts (a
    /// committed file leaves `HEAD`'s count at the next commit).
    pub async fn tree_deleted(&self, path: &str) {
        if self.counts_tree() {
            self.tree.lock().await.uploaded.remove(path);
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
            let mut failures = 0;
            loop {
                tokio::time::sleep(backoff(interval, failures)).await;
                let Some(this) = this.upgrade() else {
                    break;
                };
                let status = this.run().await;
                failures = match status.status {
                    "error" | "diverged" => failures + 1,
                    _ => 0,
                };
            }
        });
    }

    /// "Check now" and "Apply" each ask GitHub at most once per `Remote::manual_gap` per vault;
    /// `Err` is the wait left. A vault without a remote never waits (its snapshot stays local).
    pub fn manual_slot(&self, action: Manual) -> Result<(), Duration> {
        let Some(remote) = &self.remote else {
            return Ok(());
        };
        let mut last = self.manual.lock().unwrap();
        let slot = &mut last[action as usize];
        if let Some(wait) = slot.and_then(|at| remote.manual_gap.checked_sub(at.elapsed())) {
            return Err(wait);
        }
        *slot = Some(std::time::Instant::now());
        Ok(())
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
            writer: state.writer.clone(),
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

    /// "Claim writer" (ADR-034 § 5): commits `MARKER` naming this instance (`label`: its host
    /// name, `since`: now) and pushes it past a marker naming another one. Taking over from the
    /// writer the last fetch saw rebases on its marker first, so ours replaces it; a first claim
    /// racing another one meets that one's marker in the rebase: `diverged`, nothing
    /// overwritten. `Err`: this vault's snapshots do not push.
    pub async fn claim(&self, label: &str, since: &str) -> Result<Status, &'static str> {
        let (Some(git), Some(instance)) = (self.active_git(), &self.instance) else {
            return Err("Claim writer needs Git snapshots and a data dir (fluffmind.db)");
        };
        if self.mode != GitMode::Sync {
            return Err("Claim writer needs snapshots that push (git = \"sync\" or a GitHub repository with a deploy key)");
        }
        let marker = Marker {
            instance: instance.clone(),
            label: label.to_string(),
            since: since.to_string(),
        };
        let _one = self.running.lock().await;
        let seen = {
            let mut state = self.state.lock().unwrap();
            // As "Check now": a push refused before is tried again.
            state.push_refused = false;
            state.saves
        };
        let result = self.claim_with(git, &marker).await;
        Ok(self.finish(seen, result))
    }

    async fn claim_with(&self, git: &Path, marker: &Marker) -> Result<(), Problem> {
        let foreign = self
            .state
            .lock()
            .unwrap()
            .writer
            .as_ref()
            .is_some_and(|w| !w.ours);
        // Pending edits go in a snapshot of their own first. A first claim does not fetch here:
        // one racing it must meet its marker in the rebase below (`diverged`).
        let identity = match foreign {
            true => {
                self.snapshot(git, true, Push::Never).await?;
                self.identity(git).await
            }
            false => self.commit_pending(git).await?,
        };
        {
            let _writes = self.writes.lock().await;
            crate::writer::write_marker(&self.dir, marker)
                .await
                .map_err(|e| error(e.to_string()))?;
            let changed = self
                .git(git, &["status", "--porcelain", "--", MARKER])
                .await
                .map_err(error)?;
            if !changed.trim().is_empty() {
                self.git(git, &["add", "--", MARKER]).await.map_err(error)?;
                // Only the marker: a save landing meanwhile waits for the snapshot below.
                let commit = [
                    "commit",
                    "-q",
                    "--no-verify",
                    "-m",
                    CLAIM_MESSAGE,
                    "--",
                    MARKER,
                ];
                self.git(git, &[&identity[..], &commit[..]].concat())
                    .await
                    .map_err(error)?;
            }
        }
        self.snapshot(git, true, Push::Claim).await?;
        // Its fetch read the branch before the push: the marker there is ours now.
        let mut state = self.state.lock().unwrap();
        if !state.push_refused {
            state.writer = Some(Writer {
                instance: marker.instance.clone(),
                label: marker.label.clone(),
                since: marker.since.clone(),
                ours: true,
            });
        }
        Ok(())
    }

    async fn run_with(&self, apply: bool) -> Status {
        let Some(git) = self.active_git() else {
            return self.status();
        };
        let _one = self.running.lock().await;
        let seen = self.state.lock().unwrap().saves;
        let result = self.snapshot(git, apply, Push::Usual).await;
        self.finish(seen, result)
    }

    /// Records a run's outcome: the saves it covered and its problem, if any.
    fn finish(&self, seen: u64, result: Result<(), Problem>) -> Status {
        {
            let mut state = self.state.lock().unwrap();
            state.covered = state.covered.max(seen);
            state.problem = result.err();
        }
        self.status()
    }

    /// Commits whatever changed in the vault's subtree (no network); the identity flags to
    /// commit with.
    async fn commit_pending(&self, git: &Path) -> Result<Vec<&'static str>, Problem> {
        let _writes = self.writes.lock().await;
        self.ensure_repo(git).await?;
        self.check_config(git).await?;
        let identity = self.identity(git).await;
        let dirty = self
            .git(git, &["status", "--porcelain", "--", ".", EXCLUDE_TEMP])
            .await
            .map_err(error)?;
        if !dirty.trim().is_empty() {
            self.git(git, &["add", "-A", "--", ".", EXCLUDE_TEMP])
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
            // The uploads are in `HEAD` now: counted from it at the next upload.
            *self.tree.lock().await = Tree::default();
        }
        Ok(identity)
    }

    async fn snapshot(&self, git: &Path, apply: bool, push: Push) -> Result<(), Problem> {
        let identity = self.commit_pending(git).await?;
        // A GitHub vault fetches in `commit` mode too (it only skips the push).
        if self.mode == GitMode::Sync || self.remote.is_some() {
            self.ensure_repo_root(git).await?;
            self.sync(git, &identity, apply, push).await?;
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
    /// when its branch has new commits, and in `notify` mode only on `apply`. A writer marker
    /// naming another instance stops the usual push (`foreign-writer`).
    async fn sync(
        &self,
        git: &Path,
        identity: &[&str],
        apply: bool,
        push: Push,
    ) -> Result<(), Problem> {
        let branch = match &self.remote {
            Some(remote) => remote.branch.clone(),
            None => self
                .git(git, &["symbolic-ref", "--short", "HEAD"])
                .await
                .map_err(|e| error(format!("No branch checked out: {e}")))?
                .trim()
                .to_string(),
        };
        match &self.remote {
            // A GitHub vault's fetch is capped like its clone; a stopped one leaves no pack.
            Some(remote) => {
                let objects = self.dir.join(".git").join("objects");
                let cap = dir_size(&objects).saturating_add(MAX_DOWNLOAD_BYTES);
                let fetched = run_git_capped(
                    git,
                    &self.dir,
                    &["fetch", "-q", "--no-recurse-submodules", "origin"],
                    Some(&remote.env),
                    FETCH_TIMEOUT,
                    &objects,
                    cap,
                )
                .await;
                if let Err(e) = fetched {
                    remove_partial_downloads(&objects);
                    return Err(error(e));
                }
                self.state.lock().unwrap().last_fetch = Some(unix_now());
            }
            None => {
                self.git(git, &["fetch", "-q", "origin"])
                    .await
                    .map_err(error)?;
            }
        }
        let upstream = format!("refs/remotes/origin/{branch}");
        // An empty remote has no branch yet: nothing to rebase on, no marker.
        let has_upstream = self
            .git(git, &["rev-parse", "--verify", "-q", &upstream])
            .await
            .is_ok();
        let writer = match has_upstream {
            true => self.read_writer(git, &upstream).await,
            false => None,
        };
        let pushes = self.mode == GitMode::Sync && push != Push::Never;
        let stopped = writer
            .as_ref()
            .filter(|w| !w.ours && pushes && push == Push::Usual)
            .map(foreign_writer);
        self.state.lock().unwrap().writer = writer;
        if has_upstream {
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
                return stopped.map_or(Ok(()), Err);
            }
            if behind > 0 {
                if let Some(remote) = &self.remote {
                    // The tree a fast-forward or rebase would write, counted first.
                    check_tree(
                        git,
                        &self.dir,
                        &upstream,
                        Some(&remote.env),
                        MAX_TREE_BYTES,
                        MAX_TREE_FILES,
                    )
                    .await
                    .map_err(error)?;
                }
                let _writes = self.writes.lock().await;
                // A new `HEAD`: counted again at the next upload.
                self.tree.lock().await.head = None;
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
        if !pushes || self.state.lock().unwrap().push_refused {
            return Ok(());
        }
        if let Some(stopped) = stopped {
            return Err(stopped);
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

    /// `MARKER` on the fetched branch, read from Git's objects (never the work tree). A marker
    /// that does not read, is not a blob, is over `MAX_MARKER_BYTES` (never read then), or a
    /// listing that fails, is a writer nobody matches (fail closed).
    async fn read_writer(&self, git: &Path, upstream: &str) -> Option<Writer> {
        let listed = self
            .git(git, &["ls-tree", "-l", upstream, "--", MARKER])
            .await;
        let marker = match listed {
            Ok(out) if out.trim().is_empty() => return None,
            Ok(out) if listed_blob_size(out.trim()).is_some_and(|n| n <= MAX_MARKER_BYTES) => self
                .git(git, &["cat-file", "blob", &format!("{upstream}:{MARKER}")])
                .await
                .ok()
                .and_then(|text| Marker::parse(&text)),
            Ok(_) | Err(_) => None,
        };
        let marker = marker.unwrap_or(Marker {
            instance: String::new(),
            label: String::new(),
            since: String::new(),
        });
        let ours = !marker.instance.is_empty() && self.instance.as_ref() == Some(&marker.instance);
        Some(Writer {
            instance: marker.instance,
            label: marker.label,
            since: marker.since,
            ours,
        })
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

/// What one GitHub vault may download (a clone, one fetch) and check out (one tree): a small
/// repository can still pack gigabytes of repeated blobs, so the tree is counted before any
/// checkout, fast-forward or rebase writes it.
pub(crate) const MAX_DOWNLOAD_BYTES: u64 = 2 * 1024 * 1024 * 1024;
pub(crate) const MAX_TREE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
pub(crate) const MAX_TREE_FILES: u64 = 200_000;

pub(crate) fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => dir_size(&e.path()),
            Ok(_) => e.metadata().map_or(0, |m| m.len()),
            Err(_) => 0,
        })
        .sum()
}

/// `run_git`, also stopped once `watch` holds more than `max_bytes` (checked every second).
/// The caller removes what a stopped command left behind.
pub(crate) async fn run_git_capped(
    git: &Path,
    dir: &Path,
    args: &[&str],
    remote: Option<&RemoteEnv>,
    timeout: Duration,
    watch: &Path,
    max_bytes: u64,
) -> Result<String, String> {
    let mut child = git_command(git, dir, args, remote)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("git {}: {e}", args[0]))?;
    let read = |pipe: Box<dyn tokio::io::AsyncRead + Send + Unpin>| {
        tokio::spawn(async move { String::from_utf8_lossy(&read_head(pipe).await).into_owned() })
    };
    let stdout = read(Box::new(child.stdout.take().expect("piped")));
    let stderr = read(Box::new(child.stderr.take().expect("piped")));
    let start = std::time::Instant::now();
    let status = loop {
        tokio::select! {
            status = child.wait() => break status.map_err(|e| format!("git {}: {e}", args[0]))?,
            _ = tokio::time::sleep(Duration::from_secs(1)) => {
                let stop = if start.elapsed() > timeout {
                    Some(format!("git {} took longer than {} s: stopped", args[0], timeout.as_secs()))
                } else if dir_size(watch) > max_bytes {
                    Some(format!("git {} downloaded more than {} MiB: stopped", args[0], max_bytes >> 20))
                } else {
                    None
                };
                if let Some(stop) = stop {
                    let _ = child.kill().await;
                    return Err(stop);
                }
            }
        }
    };
    if status.success() {
        return Ok(stdout.await.unwrap_or_default());
    }
    let stderr = stderr.await.unwrap_or_default().trim().to_string();
    Err(if stderr.is_empty() {
        format!("git {} failed ({status})", args[0])
    } else {
        stderr
    })
}

/// Refuses a tree (`rev`) whose files would take more than `max_bytes` or number more than
/// `max_files` once checked out (`git ls-tree -r -l`: every path counts, a repeated blob too).
/// The listing is read as git writes it and git is stopped at the first entry over a cap: a
/// few KB of nested trees can list billions of paths.
pub(crate) async fn check_tree(
    git: &Path,
    dir: &Path,
    rev: &str,
    remote: Option<&RemoteEnv>,
    max_bytes: u64,
    max_files: u64,
) -> Result<(), String> {
    tree_totals(git, dir, rev, remote, max_bytes, max_files)
        .await
        .map(drop)
}

/// The `(bytes, files)` of `rev` once checked out, refused like `check_tree` past a cap.
async fn tree_totals(
    git: &Path,
    dir: &Path,
    rev: &str,
    remote: Option<&RemoteEnv>,
    max_bytes: u64,
    max_files: u64,
) -> Result<(u64, u64), String> {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt};
    let args = ["ls-tree", "-r", "-l", "-z", rev];
    run_git_with(git, dir, &args, remote, GIT_TIMEOUT, |out| async move {
        let mut out = tokio::io::BufReader::new(out);
        let (mut bytes, mut files) = (0u64, 0u64);
        let mut entry = Vec::new();
        loop {
            entry.clear();
            (&mut out)
                .take(MAX_TREE_ENTRY + 1)
                .read_until(0, &mut entry)
                .await
                .map_err(|e| format!("git ls-tree: {e}"))?;
            if entry.is_empty() {
                return Ok((bytes, files));
            }
            if entry.len() as u64 > MAX_TREE_ENTRY {
                return Err(format!(
                    "The repository has a path longer than {MAX_PATH} bytes: refused"
                ));
            }
            files += 1;
            // `<mode> <type> <object> <size>\t<path>`; `-` for a submodule.
            let size = entry
                .split(|b| *b == b'\t')
                .next()
                .and_then(|meta| std::str::from_utf8(meta).ok())
                .and_then(|meta| meta.split_whitespace().nth(3))
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            bytes = bytes.saturating_add(size);
            if files > max_files || bytes > max_bytes {
                return Err(format!(
                    "The repository's files would take more than {} MiB or {max_files} files once checked out: refused",
                    max_bytes >> 20
                ));
            }
        }
    })
    .await
}

/// The longest path `check_tree` accepts (Linux's `PATH_MAX`: a longer one cannot be checked
/// out), and so the longest `ls-tree -l -z` entry (mode, type, object id, size, path, NUL).
const MAX_PATH: u64 = 4096;
const MAX_TREE_ENTRY: u64 = MAX_PATH + 128;

/// The most of a git call's stdout or stderr held in memory: a repository sets the size of
/// some answers (a ref list, a file list, a blob, conflict messages).
const MAX_GIT_OUTPUT: u64 = 64 * 1024 * 1024;

/// All of `pipe`, or an error past `MAX_GIT_OUTPUT` (read no further).
async fn read_capped(pipe: impl tokio::io::AsyncRead + Unpin) -> Result<Vec<u8>, String> {
    use tokio::io::AsyncReadExt;
    let mut buf = Vec::new();
    pipe.take(MAX_GIT_OUTPUT + 1)
        .read_to_end(&mut buf)
        .await
        .map_err(|e| format!("git output: {e}"))?;
    if buf.len() as u64 > MAX_GIT_OUTPUT {
        return Err(format!(
            "git wrote more than {} MiB: stopped",
            MAX_GIT_OUTPUT >> 20
        ));
    }
    Ok(buf)
}

/// The first `MAX_GIT_OUTPUT` bytes of `pipe` (an error message); the rest is read and dropped,
/// so git is never blocked or stopped in the middle of a write (a rebase) by its own messages.
async fn read_head(mut pipe: impl tokio::io::AsyncRead + Unpin) -> Vec<u8> {
    use tokio::io::AsyncReadExt;
    let mut buf = Vec::new();
    let _ = (&mut pipe).take(MAX_GIT_OUTPUT).read_to_end(&mut buf).await;
    let _ = tokio::io::copy(&mut pipe, &mut tokio::io::sink()).await;
    buf
}

/// The temporary packs a stopped fetch leaves in `objects`.
pub(crate) fn remove_partial_downloads(objects: &Path) {
    for dir in [objects.join("pack"), objects.to_path_buf()] {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("tmp_") || name.starts_with("incoming-") {
                let path = entry.path();
                let _ = if path.is_dir() {
                    std::fs::remove_dir_all(&path)
                } else {
                    std::fs::remove_file(&path)
                };
            }
        }
    }
}

/// Runs `git_command`: stdout (git is stopped past `MAX_GIT_OUTPUT`: a cut answer could hide
/// a file from a check), or stderr (its head) as the error.
pub(crate) async fn run_git(
    git: &Path,
    dir: &Path,
    args: &[&str],
    remote: Option<&RemoteEnv>,
    timeout: Duration,
) -> Result<String, String> {
    run_git_with(git, dir, args, remote, timeout, |out| async move {
        read_capped(out)
            .await
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    })
    .await
}

/// Runs `git_command` with `consume` reading its stdout: `consume`'s value, or stderr as the
/// error. Git is killed at `timeout`, or as soon as `consume` fails.
async fn run_git_with<T, F>(
    git: &Path,
    dir: &Path,
    args: &[&str],
    remote: Option<&RemoteEnv>,
    timeout: Duration,
    consume: impl FnOnce(tokio::process::ChildStdout) -> F,
) -> Result<T, String>
where
    F: std::future::Future<Output = Result<T, String>>,
{
    let mut child = git_command(git, dir, args, remote)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("git {}: {e}", args[0]))?;
    let stdout = consume(child.stdout.take().expect("piped"));
    let stderr = read_head(child.stderr.take().expect("piped"));
    let run = async {
        let (value, stderr) = tokio::try_join!(stdout, async { Ok(stderr.await) })?;
        let status = child
            .wait()
            .await
            .map_err(|e| format!("git {}: {e}", args[0]))?;
        Ok::<_, String>((value, stderr, status))
    };
    let (value, stderr, status) = match tokio::time::timeout(timeout, run).await {
        Ok(Ok(done)) => done,
        Ok(Err(e)) => {
            let _ = child.kill().await;
            return Err(e);
        }
        Err(_) => {
            let _ = child.kill().await;
            return Err(format!("git {} timed out", args[0]));
        }
    };
    if status.success() {
        return Ok(value);
    }
    let stderr = String::from_utf8_lossy(&stderr).trim().to_string();
    Err(if stderr.is_empty() {
        format!("git {} failed ({status})", args[0])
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

    #[test]
    fn failing_checks_back_off_up_to_six_hours() {
        let five = Duration::from_secs(300);
        assert_eq!(backoff(five, 0), five);
        assert_eq!(backoff(five, 1), five * 2);
        assert_eq!(backoff(five, 3), five * 8);
        assert_eq!(backoff(five, 30), MAX_BACKOFF);
        // An interval above the ceiling is never shortened.
        let day = Duration::from_secs(24 * 3600);
        assert_eq!(backoff(day, 4), day);
    }

    fn test_git(dir: &Path, args: &[&str]) {
        let out = std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .current_dir(dir)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// A "git" that writes a 4 KiB temporary pack, then hangs like a slow download.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_download_over_its_cap_is_stopped_and_cleaned() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let objects = dir.path().join("objects");
        std::fs::create_dir_all(objects.join("pack")).unwrap();
        let fake = dir.path().join("git");
        std::fs::write(
            &fake,
            format!(
                "#!/bin/sh\nhead -c 4096 /dev/zero > '{}/pack/tmp_pack_x'\nmkdir '{}/incoming-y'\nexec sleep 30\n",
                objects.display(),
                objects.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let started = std::time::Instant::now();
        let stopped = run_git_capped(
            &fake,
            dir.path(),
            &["fetch"],
            None,
            Duration::from_secs(20),
            &objects,
            1024,
        )
        .await
        .unwrap_err();
        assert!(stopped.contains("downloaded more than"), "{stopped}");
        assert!(started.elapsed() < Duration::from_secs(10));
        remove_partial_downloads(&objects);
        assert!(!objects.join("pack/tmp_pack_x").exists());
        assert!(!objects.join("incoming-y").exists());
        // And a command that outlives its time is stopped too.
        let late = run_git_capped(
            &fake,
            dir.path(),
            &["fetch"],
            None,
            Duration::from_millis(500),
            &objects,
            u64::MAX,
        )
        .await
        .unwrap_err();
        assert!(late.contains("took longer"), "{late}");
    }

    #[tokio::test]
    async fn a_tree_is_counted_path_by_path() {
        let Some(git) = find_git() else { return };
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        test_git(repo, &["init", "-q", "-b", "main"]);
        for i in 0..3 {
            std::fs::write(repo.join(format!("same{i}.md")), "0123456789").unwrap();
        }
        test_git(repo, &["add", "-A"]);
        test_git(repo, &["commit", "-q", "-m", "three copies"]);
        // One blob of 10 bytes under three paths: 30 bytes, 3 files.
        assert!(check_tree(&git, repo, "HEAD", None, 30, 3).await.is_ok());
        assert!(check_tree(&git, repo, "HEAD", None, 29, 3).await.is_err());
        assert!(check_tree(&git, repo, "HEAD", None, 30, 2).await.is_err());
    }

    #[tokio::test]
    async fn git_output_is_held_up_to_its_cap() {
        use tokio::io::AsyncReadExt;
        let over = || tokio::io::repeat(b'x').take(MAX_GIT_OUTPUT + 10);
        assert!(read_capped(over())
            .await
            .unwrap_err()
            .contains("more than 64 MiB"));
        // stderr: the head is kept, the rest drained (never an error).
        assert_eq!(read_head(over()).await.len() as u64, MAX_GIT_OUTPUT);
        assert_eq!(read_capped(&b"ok"[..]).await.unwrap(), b"ok");
    }

    /// `git mktree` of `entries`: the new tree's id.
    fn mktree(dir: &Path, entries: &str) -> String {
        use std::io::Write;
        let mut child = std::process::Command::new("git")
            .arg("mktree")
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(entries.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    /// A few KB of nested trees that list 10^9 paths: git is stopped at the cap, long before
    /// its timeout and with the listing never held in memory.
    #[tokio::test]
    async fn a_tree_bomb_is_refused_at_once() {
        let Some(git) = find_git() else { return };
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        test_git(repo, &["init", "-q", "-b", "main"]);
        std::fs::write(repo.join("x"), "x").unwrap();
        let out = std::process::Command::new("git")
            .args(["hash-object", "-w", "x"])
            .current_dir(repo)
            .output()
            .unwrap();
        let blob = String::from_utf8(out.stdout).unwrap();
        let blob = blob.trim();
        let mut tree = mktree(
            repo,
            &(0..10)
                .map(|i| format!("100644 blob {blob}\tf{i}\n"))
                .collect::<String>(),
        );
        for _ in 0..8 {
            let entries = (0..10)
                .map(|i| format!("040000 tree {tree}\td{i}\n"))
                .collect::<String>();
            tree = mktree(repo, &entries);
        }
        // A lower file cap keeps the test short (the real one takes ~3 s: git's own pace).
        let start = std::time::Instant::now();
        let refused = check_tree(&git, repo, &tree, None, MAX_TREE_BYTES, 20_000)
            .await
            .unwrap_err();
        assert!(refused.contains("20000 files"), "{refused}");
        assert!(start.elapsed() < GIT_TIMEOUT / 6, "{:?}", start.elapsed());

        // One path past `MAX_PATH` is refused too.
        let long = mktree(repo, &format!("100644 blob {blob}\t{}\n", "a".repeat(250)));
        let mut deep = long;
        for _ in 0..20 {
            deep = mktree(repo, &format!("040000 tree {deep}\t{}\n", "b".repeat(250)));
        }
        let refused = check_tree(&git, repo, &deep, None, MAX_TREE_BYTES, MAX_TREE_FILES)
            .await
            .unwrap_err();
        assert!(refused.contains("longer than 4096"), "{refused}");
    }
}
