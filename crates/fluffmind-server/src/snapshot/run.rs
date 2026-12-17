//! A snapshot run: the commits (`commit.rs`), then for `sync` and GitHub vaults the fetch,
//! the replay of the remote's commits (`replay.rs`) and the push; the status it leaves.

use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;

use super::commit::Scope;
use super::{
    allowed_config_key, dir_size, error, foreign_writer, git_command, listed_blob_size,
    no_write_access, read_capped, read_head, remove_partial_downloads, replay, run_git,
    run_git_capped, run_git_with, unix_now, GitMode, Marker, Problem, Push, RemoteStatus,
    Snapshotter, Status, UpdateMode, Writer, CLAIM_MESSAGE, FETCH_TIMEOUT, GIT_TIMEOUT, MARKER,
    MAX_DOWNLOAD_BYTES, MAX_MARKER_BYTES,
};

/// A finished git call, whatever its exit code.
pub(super) struct Done {
    pub(super) code: Option<i32>,
    pub(super) stdout: Vec<u8>,
    pub(super) stderr: String,
}

impl Snapshotter {
    /// `pending` while a change waits for its commit or a commit for its push.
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
                None if !state.pending.is_empty() || state.waiting => ("pending", None),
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

    /// "Snapshot now": every author's changes.
    pub async fn run(&self) -> Status {
        self.run_with(false, Scope::All).await
    }

    /// An author's timer and a GitHub vault's periodic check: idle authors' changes only.
    pub(super) async fn run_due(&self) -> Status {
        self.run_with(false, Scope::Due).await
    }

    /// "Check now" of a GitHub vault: also tries a push again after one was refused.
    pub async fn check_now(&self) -> Status {
        self.state.lock().unwrap().push_refused = false;
        self.run_with(false, Scope::All).await
    }

    /// "Apply" of a GitHub vault in `notify` mode: brings the fetched commits in.
    pub async fn apply(&self) -> Status {
        self.run_with(true, Scope::All).await
    }

    /// The server stops: commits every pending change, with no network call and without waiting
    /// for a run in progress (its fetch may take minutes). The next run pushes. It does wait
    /// for a commit in progress: a `git add` killed at exit leaves `index.lock` behind.
    pub(crate) async fn shutdown(&self) {
        let Some(git) = self.active_git() else {
            return;
        };
        // The write lock is held for a whole `add` + `commit`, never during a fetch. Waited
        // for even with nothing pending: the run at vault open commits unrecorded files only.
        drop(self.writes.lock().await);
        if self.state.lock().unwrap().pending.is_empty() {
            return;
        }
        if let Err((_, message)) = self.commit_groups(git, Scope::All).await {
            eprintln!("vault {}: not committed at shutdown: {message}", self.vault);
        }
    }

    /// Finishes a checkout a crash interrupted (ADR-035 § 4b), before anything else reads or
    /// writes the vault. Blocks; spawns no `git` without a journal to finish.
    pub(crate) fn recover_at_open(&self) {
        let Some(git) = self.active_git() else {
            return;
        };
        let dot_git = self.dir.join(".git");
        if !(dot_git.is_file() || dot_git.join(replay::JOURNAL).is_file()) {
            return;
        }
        let recover = async {
            self.check_config(git).await?;
            self.recover(git, true).await
        };
        let result = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|e| error(e.to_string()))?
                        .block_on(recover)
                })
                .join()
                .unwrap_or_else(|_| Err(error("Recovery failed")))
        });
        if let Err(problem) = result {
            eprintln!("vault {}: {}", self.vault, problem.1);
            self.state.lock().unwrap().problem = Some(problem);
        }
    }

    /// "Claim writer" (ADR-034 § 5): commits `MARKER` naming this instance (`label`: its host
    /// name, `since`: now) and pushes it past a marker naming another one. Taking over from the
    /// writer the last fetch saw replays on its marker first, so ours replaces it; a first claim
    /// racing another one meets that one's marker in the replay: `diverged`, nothing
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
        // As "Check now": a push refused before is tried again.
        self.state.lock().unwrap().push_refused = false;
        let result = self.claim_with(git, &marker).await;
        Ok(self.finish(git, result).await)
    }

    async fn claim_with(&self, git: &Path, marker: &Marker) -> Result<(), Problem> {
        let foreign = self
            .state
            .lock()
            .unwrap()
            .writer
            .as_ref()
            .is_some_and(|w| !w.ours);
        // Pending edits go in snapshots of their own first. A first claim does not fetch here:
        // one racing it must meet its marker in the replay below (`diverged`).
        match foreign {
            true => {
                self.snapshot(git, true, Push::Never, Scope::All).await?;
                // A save during the fetch: the other writer's marker is not in yet, and a claim
                // committed on the old base would conflict with it for good.
                if self.state.lock().unwrap().behind > 0 {
                    return Err(error(
                        "Changes were saved while claiming: try Claim writer again",
                    ));
                }
            }
            false => self.commit_groups(git, Scope::All).await?,
        }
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
                let instance = self.instance_identity().await;
                let author = format!("--author={} <{}>", instance.0, instance.1);
                let commit = [
                    "commit",
                    "-q",
                    "--no-verify",
                    "--no-gpg-sign",
                    &author,
                    "-m",
                    CLAIM_MESSAGE,
                    "--",
                    MARKER,
                ];
                self.commit(git, &commit, &instance, None).await?;
            }
        }
        if self.snapshot(git, true, Push::Claim, Scope::All).await? {
            // Its fetch read the branch before the push: the marker there is ours now.
            self.state.lock().unwrap().writer = Some(Writer {
                instance: marker.instance.clone(),
                label: marker.label.clone(),
                since: marker.since.clone(),
                ours: true,
            });
        }
        Ok(())
    }

    async fn run_with(&self, apply: bool, scope: Scope) -> Status {
        let Some(git) = self.active_git() else {
            return self.status();
        };
        let _one = self.running.lock().await;
        let result = self.snapshot(git, apply, Push::Usual, scope).await;
        self.finish(git, result.map(drop)).await
    }

    /// Records a run's outcome: its problem, if any, and whether commits wait for a push.
    async fn finish(&self, git: &Path, result: Result<(), Problem>) -> Status {
        let unpushed = self.unpushed(git).await;
        {
            let mut state = self.state.lock().unwrap();
            state.waiting = unpushed;
            state.problem = result.err();
        }
        if let Some(after_run) = &self.after_run {
            after_run();
        }
        self.status()
    }

    async fn branch(&self, git: &Path) -> Result<String, Problem> {
        match &self.remote {
            Some(remote) => Ok(remote.branch.clone()),
            None => Ok(self
                .git(git, &["symbolic-ref", "--short", "HEAD"])
                .await
                .map_err(|e| error(format!("No branch checked out: {e}")))?
                .trim()
                .to_string()),
        }
    }

    /// What an earlier process left uncommitted or unpushed shows as `pending`. With `handle`
    /// (the vault just opened, ADR-035 § 2) a run also deals with it at once: nobody's timer
    /// survived, so uncommitted paths are committed as the instance. Not on a vault edit, whose
    /// pending paths `inherit` hands over with their authors.
    pub(crate) fn check_waiting(self: &Arc<Self>, handle: bool) {
        if self.active_git().is_none() {
            return;
        }
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let this = self.clone();
        runtime.spawn(async move {
            let Some(git) = this.active_git() else {
                return;
            };
            let _one = this.running.lock().await;
            // Not a repository, or one refused: the next run says so.
            if this.check_config(git).await.is_err() {
                return;
            }
            let dirty = this.dirty(git).await.is_ok_and(|d| !d.is_empty());
            let waiting = dirty || this.unpushed(git).await;
            this.state.lock().unwrap().waiting |= waiting;
            if waiting && handle {
                let result = this.snapshot(git, false, Push::Usual, Scope::Due).await;
                this.finish(git, result.map(drop)).await;
            }
        });
    }

    /// Snapshots that push have commits their remote branch does not.
    async fn unpushed(&self, git: &Path) -> bool {
        if self.mode != GitMode::Sync || self.state.lock().unwrap().push_refused {
            return false;
        }
        let Ok(branch) = self.branch(git).await else {
            return false;
        };
        let range = format!("refs/remotes/origin/{branch}..HEAD");
        match self.git(git, &["rev-list", "--count", &range]).await {
            Ok(count) => count.trim() != "0",
            // No remote branch yet: any commit waits.
            Err(_) => self
                .git(git, &["rev-parse", "--verify", "-q", "HEAD"])
                .await
                .is_ok(),
        }
    }

    /// Whether this run pushed.
    async fn snapshot(
        &self,
        git: &Path,
        apply: bool,
        push: Push,
        scope: Scope,
    ) -> Result<bool, Problem> {
        self.commit_groups(git, scope).await?;
        // A GitHub vault fetches in `commit` mode too (it only skips the push).
        if self.mode == GitMode::Sync || self.remote.is_some() {
            self.ensure_repo_root(git).await?;
            return self.sync(git, apply, push).await;
        }
        Ok(false)
    }

    /// `sync` brings commits in and pushes the whole repository: refused when the vault is only
    /// a subfolder of it (the subtree commits above still ran).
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
    pub(super) async fn ensure_repo(&self, git: &Path) -> Result<(), Problem> {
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
    pub(super) async fn check_config(&self, git: &Path) -> Result<(), Problem> {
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

    /// Fetch, bring `origin/<branch>` in (`replay`, only when nothing is pending), push (`sync`
    /// only). A GitHub vault in `notify` mode waits for `apply`. A writer marker naming another
    /// instance stops the usual push (`foreign-writer`).
    async fn sync(&self, git: &Path, apply: bool, push: Push) -> Result<bool, Problem> {
        let branch = self.branch(git).await?;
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
        // An empty remote has no branch yet: nothing to bring in, no marker.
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
            let behind = self
                .git(git, &["rev-list", "--count", &format!("HEAD..{upstream}")])
                .await
                // No commit yet: everything there is new.
                .map_or(1, |out| out.trim().parse::<u64>().unwrap_or(0));
            let notify = self
                .remote
                .as_ref()
                .is_some_and(|r| r.update == UpdateMode::Notify);
            if behind > 0 {
                // In `notify` mode until "Apply", and in any mode while someone writes:
                // neither brought in nor pushed (the remote would refuse it).
                let waits = (notify && !apply) || !self.settled(git).await?;
                if waits || !self.replay(git, &upstream).await? {
                    self.state.lock().unwrap().behind = behind;
                    return stopped.map_or(Ok(false), Err);
                }
                if let (Some(_), Some(on_change)) = (&self.remote, &self.on_change) {
                    on_change();
                }
            }
        }
        self.state.lock().unwrap().behind = 0;
        if !pushes || self.state.lock().unwrap().push_refused {
            return Ok(false);
        }
        if let Some(stopped) = stopped {
            return Err(stopped);
        }
        let refspec = format!("HEAD:refs/heads/{branch}");
        match self.git(git, &["push", "origin", &refspec]).await {
            Ok(_) => Ok(true),
            Err(e) if e.contains("[rejected]") => Err((
                "diverged",
                "Push rejected: the remote moved on, local commits kept".into(),
            )),
            Err(e) if self.remote.is_some() && no_write_access(&e) => {
                self.state.lock().unwrap().push_refused = true;
                Ok(false)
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
    pub(super) async fn git(&self, git: &Path, args: &[&str]) -> Result<String, String> {
        let remote = self.remote.as_ref().map(|r| &r.env);
        run_git(git, &self.dir, args, remote, GIT_TIMEOUT).await
    }

    /// stdout as bytes.
    pub(super) async fn output(&self, git: &Path, args: &[&str]) -> Result<Vec<u8>, Problem> {
        let remote = self.remote.as_ref().map(|r| &r.env);
        run_git_with(git, &self.dir, args, remote, GIT_TIMEOUT, read_capped)
            .await
            .map_err(error)
    }

    /// A git call with `env` added and `input` on stdin; a failing exit is in `Done::code`.
    pub(super) async fn git_input(
        &self,
        git: &Path,
        args: &[&str],
        env: &[(&str, &str)],
        input: Option<&[u8]>,
    ) -> Result<Done, String> {
        use tokio::io::AsyncWriteExt;
        let remote = self.remote.as_ref().map(|r| &r.env);
        let mut command = git_command(git, &self.dir, args, remote);
        command
            .envs(env.iter().copied())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if input.is_some() {
            command.stdin(Stdio::piped());
        }
        let mut child = command
            .spawn()
            .map_err(|e| format!("git {}: {e}", args[0]))?;
        let stdin = child.stdin.take();
        let write = async {
            if let (Some(mut stdin), Some(input)) = (stdin, input) {
                // A git that stopped reading says why on stderr.
                let _ = stdin.write_all(input).await;
            }
        };
        let stdout = read_capped(child.stdout.take().expect("piped"));
        let stderr = read_head(child.stderr.take().expect("piped"));
        let run = async {
            let (_, stdout, stderr) = tokio::join!(write, stdout, stderr);
            let status = child
                .wait()
                .await
                .map_err(|e| format!("git {}: {e}", args[0]))?;
            Ok::<_, String>(Done {
                code: status.code(),
                stdout: stdout?,
                stderr: String::from_utf8_lossy(&stderr).trim().to_string(),
            })
        };
        match tokio::time::timeout(GIT_TIMEOUT, run).await {
            Ok(done) => done,
            // Dropping the child kills it.
            Err(_) => Err(format!("git {} timed out", args[0])),
        }
    }

    /// A `git commit` with the instance as committer.
    pub(super) async fn commit(
        &self,
        git: &Path,
        args: &[&str],
        committer: &(String, String),
        message: Option<&[u8]>,
    ) -> Result<(), Problem> {
        let env = [
            ("GIT_COMMITTER_NAME", committer.0.as_str()),
            ("GIT_COMMITTER_EMAIL", committer.1.as_str()),
        ];
        let done = self
            .git_input(git, args, &env, message)
            .await
            .map_err(error)?;
        match done.code {
            Some(0) => Ok(()),
            _ => Err(error(done.stderr)),
        }
    }
}
