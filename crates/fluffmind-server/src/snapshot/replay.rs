//! Bringing remote commits in without ever writing a conflict marker in the vault (ADR-035
//! § 4a): the local commits are replayed on the remote branch in memory, and only a replay with
//! no conflict moves the branch and the files. That checkout is journaled (§ 4b): cut short, it
//! is finished on the spot or at the next start, before anything is committed.

use std::path::{Path, PathBuf};

use super::{error, Problem, Snapshotter};

/// `<old> <onto>`, in the git directory: never in the work tree, never committed.
pub(super) const JOURNAL: &str = "fluffmind-replay";
/// `merge-tree --write-tree --merge-base` (Git 2.40).
const MIN_GIT: (u32, u32) = (2, 40);

const NO_OID: &str = "0000000000000000000000000000000000000000";

fn diverged(message: impl Into<String>) -> Problem {
    ("diverged", message.into())
}

/// `git version 2.43.0…` → `(2, 43)`.
fn version(text: &str) -> Option<(u32, u32)> {
    let mut parts = text.split_whitespace().nth(2)?.split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

/// One path the checkout may touch: `onto`'s entry (`mode` `000000`: none) and both contents.
struct Delta {
    path: String,
    mode: String,
    old: Option<String>,
    new: Option<String>,
}

impl Snapshotter {
    /// Replays `HEAD`'s commits missing from `upstream` on it, checks the result's tree and
    /// moves the branch and the files there. `false`: nothing moved, try again next run.
    pub(super) async fn replay(&self, git: &Path, upstream: &str) -> Result<bool, Problem> {
        // A probe that fails is asked again at the next replay.
        let new_enough = *self
            .new_enough
            .get_or_try_init(|| async {
                let out = self.git(git, &["--version"]).await.map_err(error)?;
                Ok::<_, Problem>(version(&out).is_some_and(|v| v >= MIN_GIT))
            })
            .await?;
        if !new_enough {
            return Err(diverged(
                "Update Git to 2.40 or later to bring remote changes in",
            ));
        }
        let rev = |name: String| async move {
            self.git(git, &["rev-parse", "--verify", "-q", &name])
                .await
                .map(|out| out.trim().to_string())
        };
        let Ok(old) = rev("HEAD".into()).await else {
            return Err(diverged(
                "Local and remote have unrelated histories: local commits kept",
            ));
        };
        let onto = self.replayed(git, &old, upstream).await?;
        if let Some(remote) = &self.remote {
            // The tree the checkout would write, counted first.
            super::check_tree(
                git,
                &self.dir,
                &onto,
                Some(&remote.env),
                super::MAX_TREE_BYTES,
                super::MAX_TREE_FILES,
            )
            .await
            .map_err(error)?;
        }
        if onto == old {
            return Ok(true);
        }
        let _writes = self.writes.lock().await;
        // A save, or a commit made outside the app, since: next run.
        if !self.settled(git).await? || rev("HEAD".into()).await.ok() != Some(old.clone()) {
            return Ok(false);
        }
        // A new `HEAD`: counted again at the next upload.
        self.tree.lock().await.head = None;
        let journal = self.journal(git).await?;
        write_synced(&journal, &format!("{old} {onto}\n")).map_err(|e| {
            // A partial journal would block every commit, and nothing was checked out.
            let _ = std::fs::remove_file(&journal);
            error(format!("Update journal not written: {e}"))
        })?;
        let checkout = async {
            self.git(git, &["read-tree", "-m", "-u", &old, &onto])
                .await?;
            self.git(git, &["update-ref", "HEAD", &onto, &old]).await
        };
        match checkout.await {
            Ok(_) => {
                let _ = std::fs::remove_file(&journal);
            }
            Err(failed) => {
                // A git we killed (timeout) leaves its lock.
                self.recover(git, failed.ends_with("timed out")).await?;
                if rev("HEAD".into()).await.ok() != Some(onto) {
                    return Err(error(format!("Update failed: {failed}")));
                }
            }
        }
        Ok(true)
    }

    /// The commit `HEAD`'s local commits give once replayed on `upstream`, in memory only.
    async fn replayed(&self, git: &Path, old: &str, upstream: &str) -> Result<String, Problem> {
        let line = |args: Vec<String>| async move {
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            self.git(git, &args).await.map(|out| out.trim().to_string())
        };
        let mut onto = line(vec!["rev-parse".into(), upstream.into()])
            .await
            .map_err(error)?;
        let local = line(vec![
            "rev-list".into(),
            "--reverse".into(),
            "--topo-order".into(),
            "--parents".into(),
            format!("{upstream}..{old}"),
        ])
        .await
        .map_err(error)?;
        let committer = self.instance_identity().await;
        for commit in local.lines() {
            let mut ids = commit.split_whitespace();
            let (Some(commit), parent, merged) = (ids.next(), ids.next(), ids.next()) else {
                continue;
            };
            let Some(parent) = parent else {
                return Err(diverged(
                    "Local and remote have unrelated histories: local commits kept",
                ));
            };
            if merged.is_some() {
                return Err(diverged(
                    "A local merge commit cannot be replayed: local commits kept, merge or rebase by hand",
                ));
            }
            let base = format!("--merge-base={parent}");
            let args = ["merge-tree", "--write-tree", &base, &onto, commit];
            let merged = self.git_input(git, &args, &[], None).await.map_err(error)?;
            match merged.code {
                Some(0) => {}
                Some(1) => {
                    return Err(diverged(
                        "Local and remote changes conflict: local commits kept, resolve by hand, then snapshot again",
                    ))
                }
                _ => return Err(error(merged.stderr)),
            }
            let tree = String::from_utf8_lossy(&merged.stdout)
                .lines()
                .next()
                .unwrap_or_default()
                .to_string();
            // Already upstream: dropped, as a rebase does.
            let onto_tree = line(vec!["rev-parse".into(), format!("{onto}^{{tree}}")])
                .await
                .map_err(error)?;
            if tree == onto_tree {
                continue;
            }
            let info = self
                .git(
                    git,
                    &[
                        "log",
                        "-1",
                        "--date=raw",
                        "--format=%an%x00%ae%x00%ad%x00%B",
                        commit,
                    ],
                )
                .await
                .map_err(error)?;
            let mut info = info.splitn(4, '\0');
            let mut field = || info.next().unwrap_or_default().to_string();
            let (name, email, date, message) = (field(), field(), field(), field());
            let env = [
                ("GIT_AUTHOR_NAME", name.as_str()),
                ("GIT_AUTHOR_EMAIL", email.as_str()),
                ("GIT_AUTHOR_DATE", date.as_str()),
                ("GIT_COMMITTER_NAME", committer.0.as_str()),
                ("GIT_COMMITTER_EMAIL", committer.1.as_str()),
            ];
            let args = ["commit-tree", &tree, "-p", &onto];
            let made = self
                .git_input(git, &args, &env, Some(message.as_bytes()))
                .await
                .map_err(error)?;
            if made.code != Some(0) {
                return Err(error(made.stderr));
            }
            onto = String::from_utf8_lossy(&made.stdout).trim().to_string();
        }
        Ok(onto)
    }

    async fn journal(&self, git: &Path) -> Result<PathBuf, Problem> {
        let path = self
            .git(git, &["rev-parse", "--git-path", JOURNAL])
            .await
            .map_err(error)?;
        Ok(self.dir.join(path.trim_end_matches(['\r', '\n'])))
    }

    /// Finishes an interrupted checkout (§ 4b step 4). Every path it could have touched must
    /// hold its old or new content, else nothing is touched and the journal stays: no commit
    /// runs on this vault until then. `stale_lock`: an `index.lock` is our killed git's.
    pub(super) async fn recover(&self, git: &Path, stale_lock: bool) -> Result<(), Problem> {
        // Not a repository: nothing was journaled.
        let Ok(journal) = self.journal(git).await else {
            return Ok(());
        };
        let Ok(text) = std::fs::read_to_string(&journal) else {
            return Ok(());
        };
        let attention =
            |what: String| error(format!("An interrupted update needs attention: {what}"));
        let mut ids = text.split_whitespace();
        let (Some(old), Some(onto)) = (ids.next(), ids.next()) else {
            return Err(attention(format!("{} does not read", journal.display())));
        };
        let head = self
            .git(git, &["rev-parse", "--verify", "-q", "HEAD"])
            .await
            .map_err(|e| attention(e.to_string()))?;
        let head = head.trim();
        let deltas = self.deltas(git, old, onto).await?;
        let mut third = Vec::new();
        for delta in &deltas {
            let actual = self.content(git, &delta.path).await?;
            // A folder where a file goes: only files the update removes may be in it.
            let blocked = delta.new.is_some() && holds_others(&self.dir, &delta.path, &deltas);
            if blocked || (actual != delta.old && actual != delta.new) {
                third.push(delta.path.as_str());
            }
        }
        if head != old && head != onto {
            return Err(attention("HEAD moved".into()));
        }
        if !third.is_empty() {
            return Err(attention(third.join(", ")));
        }
        if stale_lock {
            let lock = self
                .git(git, &["rev-parse", "--git-path", "index.lock"])
                .await
                .map_err(error)?;
            let _ = std::fs::remove_file(self.dir.join(lock.trim()));
        }
        // Only these entries: the rest of the index stays as it is.
        let mut index = Vec::new();
        for delta in &deltas {
            let oid = delta.new.as_deref().unwrap_or(NO_OID);
            let mode = match delta.new {
                Some(_) => delta.mode.as_str(),
                None => "0",
            };
            index.extend_from_slice(format!("{mode} {oid}\t{}\0", delta.path).as_bytes());
        }
        self.checked(git, &["update-index", "-z", "--index-info"], &index)
            .await?;
        // Removals first: a file may give way to a folder.
        for delta in deltas.iter().filter(|d| d.new.is_none()) {
            let path = self.dir.join(&delta.path);
            if path.symlink_metadata().is_ok_and(|m| !m.is_dir()) {
                std::fs::remove_file(&path)
                    .map_err(|e| attention(format!("{}: {e}", delta.path)))?;
                let mut parent = path.parent();
                while let Some(dir) = parent.filter(|d| *d != self.dir) {
                    if std::fs::remove_dir(dir).is_err() {
                        break;
                    }
                    parent = dir.parent();
                }
            }
        }
        let mut present = Vec::new();
        for delta in deltas.iter().filter(|d| d.new.is_some()) {
            present.extend_from_slice(delta.path.as_bytes());
            present.push(0);
        }
        if !present.is_empty() {
            self.checked(git, &["checkout-index", "-f", "-z", "--stdin"], &present)
                .await?;
        }
        if head == old {
            self.git(git, &["update-ref", "HEAD", onto, old])
                .await
                .map_err(error)?;
        }
        std::fs::remove_file(&journal).map_err(|e| error(e.to_string()))?;
        self.tree.lock().await.head = None;
        Ok(())
    }

    async fn checked(&self, git: &Path, args: &[&str], input: &[u8]) -> Result<(), Problem> {
        let done = self
            .git_input(git, args, &[], Some(input))
            .await
            .map_err(error)?;
        match done.code {
            Some(0) => Ok(()),
            _ => Err(error(format!(
                "An interrupted update needs attention: {}",
                done.stderr
            ))),
        }
    }

    async fn deltas(&self, git: &Path, old: &str, onto: &str) -> Result<Vec<Delta>, Problem> {
        let out = self
            .git(git, &["diff-tree", "-r", "--no-renames", "-z", old, onto])
            .await
            .map_err(error)?;
        let mut parts = out.split('\0');
        let mut deltas = Vec::new();
        while let (Some(meta), Some(path)) = (parts.next(), parts.next()) {
            // `:<old mode> <new mode> <old oid> <new oid> <status>`
            let fields: Vec<&str> = meta.trim_start_matches(':').split(' ').collect();
            let [_, mode, before, after, _] = fields[..] else {
                continue;
            };
            let oid = |o: &str| (!o.bytes().all(|b| b == b'0')).then(|| o.to_string());
            deltas.push(Delta {
                path: path.to_string(),
                mode: mode.to_string(),
                old: oid(before),
                new: oid(after),
            });
        }
        Ok(deltas)
    }

    /// The blob id the file at `path` would have, `None` without a file there.
    async fn content(&self, git: &Path, path: &str) -> Result<Option<String>, Problem> {
        let full = self.dir.join(path);
        let Ok(meta) = full.symlink_metadata() else {
            return Ok(None);
        };
        if meta.is_dir() {
            return Ok(None);
        }
        let out = if meta.is_symlink() {
            let target = std::fs::read_link(&full).map_err(|e| error(e.to_string()))?;
            let target = target.to_string_lossy().into_owned();
            let done = self
                .git_input(
                    git,
                    &["hash-object", "--stdin"],
                    &[],
                    Some(target.as_bytes()),
                )
                .await
                .map_err(error)?;
            String::from_utf8_lossy(&done.stdout).into_owned()
        } else {
            self.git(git, &["hash-object", "--", path])
                .await
                .map_err(error)?
        };
        Ok(Some(out.trim().to_string()))
    }
}

/// Whether `path` is a folder holding a file that is not one of `deltas`' removals.
fn holds_others(dir: &Path, path: &str, deltas: &[Delta]) -> bool {
    let full = dir.join(path);
    if !full.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return false;
    }
    let Ok(entries) = std::fs::read_dir(&full) else {
        return true;
    };
    entries.into_iter().any(|entry| {
        let Ok(entry) = entry else {
            return true;
        };
        let child = format!("{path}/{}", entry.file_name().to_string_lossy());
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            return holds_others(dir, &child, deltas);
        }
        !deltas.iter().any(|d| d.path == child && d.new.is_none())
    })
}

fn write_synced(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut file = std::fs::File::create(path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::version;

    #[test]
    fn git_versions() {
        assert_eq!(version("git version 2.43.0\n"), Some((2, 43)));
        assert_eq!(version("git version 2.39.3 (Apple Git-146)"), Some((2, 39)));
        assert_eq!(version("git version 2.45.1.windows.1"), Some((2, 45)));
        assert_eq!(version(""), None);
    }
}
