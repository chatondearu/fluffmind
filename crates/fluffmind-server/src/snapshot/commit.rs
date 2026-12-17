//! Who wrote what since the last commit, and one commit per author of it (PRD-053 A1,
//! ADR-035 § 1–4).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use tokio::time::Instant;

use super::message::{self, Item};
use super::{error, Problem, Snapshotter, EXCLUDE_TEMP};

/// Past this many bytes of paths, `add` and `commit` read them from a file (Windows caps a
/// command line at 32 KiB).
const MAX_ARG_PATHS: usize = 20_000;

/// Who a change is attributed to: the solo owner, an account, or the instance (sync-engine
/// pulls, and what nobody recorded).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Author {
    Owner,
    User(i64),
    Instance,
}

/// The path a change came through (`Fluffmind-Via:`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Via {
    Web,
    Agent(String),
    Device(String),
}

impl std::fmt::Display for Via {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Web => f.write_str("web"),
            Self::Agent(name) => write!(f, "agent {name}"),
            Self::Device(label) => write!(f, "device {label}"),
        }
    }
}

/// The author of a write and its path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Actor {
    pub(crate) author: Author,
    pub(crate) via: Option<Via>,
}

impl Actor {
    pub(crate) const INSTANCE: Self = Self {
        author: Author::Instance,
        via: None,
    };
}

/// One path a write changed, vault-relative: a file, or a folder and all under it. `from`:
/// where a move brought it from.
#[derive(Clone, Debug, Default)]
pub(crate) struct Change {
    pub(crate) path: String,
    pub(crate) from: Option<String>,
    pub(crate) folder: bool,
}

impl Change {
    pub(crate) fn file(path: String) -> Self {
        Self {
            path,
            ..Default::default()
        }
    }
}

/// What `pending` holds of one path until it is committed.
#[derive(Clone, Debug)]
pub(super) struct Touch {
    author: Author,
    others: BTreeSet<Author>,
    via: Option<Via>,
    from: Option<String>,
    folder: bool,
    seq: u64,
}

/// An author's writing session: their group is due once `delay` passed since `last`.
pub(super) struct Activity {
    since: Instant,
    last: Instant,
    delay: Duration,
    token: u64,
}

#[cfg(test)]
impl Activity {
    /// As if its author had paused long enough.
    pub(super) fn expire(&mut self) {
        self.delay = Duration::ZERO;
    }
}

/// Which groups a run commits: the idle authors' (timers, the periodic check) or every one
/// (an explicit action, a shutdown).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Scope {
    Due,
    All,
}

/// One path `git status` lists, relative to the vault (raw bytes: a name may not be UTF-8).
pub(super) struct Dirty {
    /// The work tree column: `b' '` when the change is staged already.
    unstaged: u8,
    path: Vec<u8>,
}

impl Dirty {
    fn name(&self) -> std::borrow::Cow<'_, str> {
        String::from_utf8_lossy(&self.path)
    }
}

/// The entry naming `path`: its own, else the deepest folder entry above it, so a folder never
/// takes a path another entry names (PRD-053 F9).
fn owner<'a>(pending: &'a BTreeMap<String, Touch>, path: &str) -> Option<(&'a str, &'a Touch)> {
    if let Some((key, touch)) = pending.get_key_value(path) {
        return Some((key, touch));
    }
    let mut above = path;
    while let Some((folder, _)) = above.rsplit_once('/') {
        if let Some((key, touch)) = pending.get_key_value(folder).filter(|(_, t)| t.folder) {
            return Some((key, touch));
        }
        above = folder;
    }
    None
}

impl Snapshotter {
    /// A write went through the API: its author's changes are committed once they are idle.
    pub(crate) fn touched(self: &Arc<Self>, actor: &Actor, changes: &[Change]) {
        if self.active_git().is_none() || changes.is_empty() {
            return;
        }
        let now = Instant::now();
        let (token, delay) = {
            let mut guard = self.state.lock().unwrap();
            let state = &mut *guard;
            // A move's target first: it takes over what its source's entry knew.
            for change in changes {
                let mut others = BTreeSet::new();
                let mut from = None;
                if let Some(previous) = state.pending.remove(&change.path) {
                    others = previous.others;
                    others.insert(previous.author);
                    from = previous.from;
                }
                if let Some(source) = &change.from {
                    let mut origin = source.clone();
                    if let Some(entry) = state.pending.get(source) {
                        others.extend(entry.others.iter().copied());
                        others.insert(entry.author);
                        origin = entry.from.clone().unwrap_or(origin);
                    }
                    from = Some(origin);
                }
                // A folder moved or deleted takes what was pending under it: its mover's commit,
                // the earlier authors as co-authors. A folder only created takes nothing.
                let gone = match &change.from {
                    Some(source) => Some(source),
                    None => (change.folder && !self.dir.join(&change.path).exists())
                        .then_some(&change.path),
                };
                if let Some(root) = gone.filter(|_| change.folder) {
                    let prefix = format!("{root}/");
                    state.pending.retain(|path, entry| {
                        let under = path.starts_with(&prefix);
                        if under {
                            others.extend(entry.others.iter().copied());
                            others.insert(entry.author);
                        }
                        !under
                    });
                }
                others.remove(&actor.author);
                state.seq += 1;
                let touch = Touch {
                    author: actor.author,
                    others,
                    via: actor.via.clone(),
                    from,
                    folder: change.folder,
                    seq: state.seq,
                };
                state.pending.insert(change.path.clone(), touch);
            }
            let activity = state.authors.entry(actor.author).or_insert(Activity {
                since: now,
                last: now,
                delay: self.idle,
                token: 0,
            });
            // A pause long enough to have committed starts a new session.
            if now - activity.last >= activity.delay {
                activity.since = now;
            }
            activity.delay = match now - activity.since >= self.long_after {
                true => self.long_pause,
                false => self.idle,
            };
            activity.last = now;
            activity.token += 1;
            (activity.token, activity.delay)
        };
        self.arm(actor.author, token, delay);
    }

    /// Commits `author`'s group after `delay`, unless they write again meanwhile.
    fn arm(self: &Arc<Self>, author: Author, token: u64, delay: Duration) {
        let this = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(delay).await;
            let due = {
                let state = this.state.lock().unwrap();
                state.authors.get(&author).is_some_and(|a| a.token == token)
            };
            if due {
                this.run_due().await;
            }
        });
    }

    /// Takes over what `old`, the snapshotter of the same folder before a vault edit, had not
    /// committed, and its authors' timers.
    pub(crate) fn inherit(self: &Arc<Self>, old: &Snapshotter) {
        if old.dir != self.dir || self.active_git().is_none() {
            return;
        }
        let (pending, authors, seq) = {
            let mut old = old.state.lock().unwrap();
            (
                std::mem::take(&mut old.pending),
                std::mem::take(&mut old.authors),
                old.seq,
            )
        };
        let timers: Vec<_> = authors
            .iter()
            .map(|(author, a)| (*author, a.token, a.delay.saturating_sub(a.last.elapsed())))
            .collect();
        {
            let mut state = self.state.lock().unwrap();
            (state.pending, state.authors, state.seq) = (pending, authors, seq);
        }
        if tokio::runtime::Handle::try_current().is_ok() {
            for (author, token, delay) in timers {
                self.arm(author, token, delay);
            }
        }
    }

    /// What `git status` lists under the vault, temp files apart.
    pub(super) async fn dirty(&self, git: &Path) -> Result<Vec<Dirty>, Problem> {
        // Status paths are relative to the repository's top level.
        let prefix = self
            .git(git, &["rev-parse", "--show-prefix"])
            .await
            .map_err(error)?;
        let prefix = prefix.trim_end_matches(['\r', '\n']).as_bytes();
        let args = [
            "status",
            "--porcelain",
            "-z",
            "--untracked-files=all",
            "--no-renames",
            "--",
            ".",
            EXCLUDE_TEMP,
        ];
        let out = self.output(git, &args).await?;
        Ok(out
            .split(|b| *b == 0)
            .filter(|entry| entry.len() > 3)
            .filter_map(|entry| {
                Some(Dirty {
                    unstaged: entry[1],
                    path: entry[3..].strip_prefix(prefix)?.to_vec(),
                })
            })
            .collect())
    }

    /// Nothing is being written: no pending change, a clean vault.
    pub(super) async fn settled(&self, git: &Path) -> Result<bool, Problem> {
        let clean = self.dirty(git).await?.is_empty();
        Ok(clean && self.state.lock().unwrap().pending.is_empty())
    }

    /// One commit per author whose group `scope` takes, then one of what nobody recorded (no
    /// network).
    pub(super) async fn commit_groups(&self, git: &Path, scope: Scope) -> Result<(), Problem> {
        let _writes = self.writes.lock().await;
        self.ensure_repo(git).await?;
        self.check_config(git).await?;
        // Never a commit over a half-done update.
        self.recover(git, false).await?;
        let dirty = self.dirty(git).await?;
        // Read after the status: a write it lists has recorded itself by now.
        let (pending, due) = {
            let state = self.state.lock().unwrap();
            let now = Instant::now();
            let due: BTreeSet<Author> = state
                .authors
                .iter()
                .filter(|(_, a)| scope == Scope::All || now - a.last >= a.delay)
                .map(|(author, _)| *author)
                .collect();
            (state.pending.clone(), due)
        };
        let mut groups: BTreeMap<Author, Vec<(&Dirty, Option<&str>)>> = BTreeMap::new();
        let mut unrecorded = Vec::new();
        for file in &dirty {
            match owner(&pending, &file.name()) {
                Some((key, touch)) if due.contains(&touch.author) => {
                    groups
                        .entry(touch.author)
                        .or_default()
                        .push((file, Some(key)));
                }
                // An author still writing.
                Some(_) => {}
                None => unrecorded.push((file, None)),
            }
        }
        for (author, files) in &groups {
            self.commit_group(git, *author, files, &pending).await?;
        }
        {
            // Their entries are done, a path without any change included (created then
            // deleted, ignored); one written again meanwhile stays.
            let mut guard = self.state.lock().unwrap();
            let state = &mut *guard;
            state.pending.retain(|path, touch| {
                let done = due.contains(&touch.author)
                    && pending.get(path).is_some_and(|seen| seen.seq == touch.seq);
                !done
            });
            let writing: BTreeSet<Author> = state.pending.values().map(|t| t.author).collect();
            state.authors.retain(|author, _| writing.contains(author));
        }
        if !unrecorded.is_empty() {
            self.commit_group(git, Author::Instance, &unrecorded, &pending)
                .await?;
        }
        Ok(())
    }

    /// Commits `files` (each with the `pending` entry naming it) as `author`.
    async fn commit_group(
        &self,
        git: &Path,
        author: Author,
        files: &[(&Dirty, Option<&str>)],
        pending: &BTreeMap<String, Touch>,
    ) -> Result<(), Problem> {
        // A change staged already would match no `add` (a staged deletion).
        let unstaged: Vec<&[u8]> = files
            .iter()
            .filter(|(f, _)| f.unstaged != b' ')
            .map(|(f, _)| f.path.as_slice())
            .collect();
        if !unstaged.is_empty() {
            let specs = self.pathspecs(git, &unstaged).await?;
            let mut args = vec!["add", "-A"];
            args.extend(specs.iter().map(String::as_str));
            self.git(git, &args).await.map_err(error)?;
        }
        // What the commit will hold: none for a change Git sees nothing in.
        let args = [
            "diff",
            "--cached",
            "--name-status",
            "-z",
            "--no-renames",
            "--relative",
        ];
        let out = self.output(git, &args).await?;
        let mut parts = out.split(|b| *b == 0);
        let mut staged: BTreeMap<&[u8], u8> = BTreeMap::new();
        while let (Some(status), Some(path)) = (parts.next(), parts.next()) {
            staged.insert(path, status.first().copied().unwrap_or(b'M'));
        }
        let files: Vec<(&[u8], u8, Option<&str>)> = files
            .iter()
            .filter_map(|(f, key)| {
                let status = *staged.get(f.path.as_slice())?;
                Some((f.path.as_slice(), status, *key))
            })
            .collect();
        if files.is_empty() {
            return Ok(());
        }
        let touches: BTreeMap<&str, &Touch> = files
            .iter()
            .filter_map(|(_, _, key)| key.and_then(|k| Some((k, pending.get(k)?))))
            .collect();

        let names: Vec<(String, u8)> = files
            .iter()
            .map(|(path, status, _)| (String::from_utf8_lossy(path).into_owned(), *status))
            .collect();
        let vias: BTreeSet<String> = touches
            .values()
            .filter_map(|t| t.via.as_ref().map(Via::to_string))
            .collect();
        let others: BTreeSet<Author> = touches
            .values()
            .flat_map(|t| t.others.iter().copied())
            .filter(|other| *other != author)
            .collect();
        let mut coauthors = BTreeSet::new();
        for other in others {
            let (name, email) = self.identity_of(git, other).await;
            coauthors.insert(format!("{name} <{email}>"));
        }
        let message = message::message(
            items(&names, &touches),
            &self.vault,
            &vias.into_iter().collect::<Vec<_>>(),
            &coauthors.into_iter().collect::<Vec<_>>(),
        );
        let (name, email) = self.identity_of(git, author).await;
        let author = format!("--author={name} <{email}>");
        let paths: Vec<&[u8]> = files.iter().map(|(path, _, _)| *path).collect();
        let specs = self.pathspecs(git, &paths).await?;
        // A pathspec commits only these, never what else is staged here or in an enclosing
        // repository.
        // Never signed: nobody answers a passphrase prompt, and a failed signature commits nothing.
        let mut args = vec![
            "commit",
            "-q",
            "--no-verify",
            "--no-gpg-sign",
            &author,
            "-F",
            "-",
        ];
        args.extend(specs.iter().map(String::as_str));
        let committer = self.instance_identity().await;
        self.commit(git, &args, &committer, Some(message.as_bytes()))
            .await?;
        // The committed uploads are in `HEAD` now: counted from it at the next upload.
        let mut tree = self.tree.lock().await;
        tree.head = None;
        for (path, _) in &names {
            tree.uploaded.remove(path);
        }
        Ok(())
    }

    /// The arguments naming exactly `paths`, taken literally (`[`, `*`, `?` in a name match
    /// nothing else).
    async fn pathspecs(&self, git: &Path, paths: &[&[u8]]) -> Result<Vec<String>, Problem> {
        let size: usize = paths.iter().map(|p| p.len() + 12).sum();
        let text: Option<Vec<&str>> = paths.iter().map(|p| std::str::from_utf8(p).ok()).collect();
        if let Some(text) = text.filter(|_| size <= MAX_ARG_PATHS) {
            return Ok(std::iter::once("--".to_string())
                .chain(text.iter().map(|p| format!(":(literal){p}")))
                .collect());
        }
        let file = self
            .git(git, &["rev-parse", "--git-path", "fluffmind-paths"])
            .await
            .map_err(error)?;
        let file = self.dir.join(file.trim_end_matches(['\r', '\n']));
        let mut list = Vec::with_capacity(size);
        for path in paths {
            list.extend_from_slice(b":(literal)");
            list.extend_from_slice(path);
            list.push(0);
        }
        std::fs::write(&file, list).map_err(|e| error(e.to_string()))?;
        Ok(vec![
            format!("--pathspec-from-file={}", file.display()),
            "--pathspec-file-nul".into(),
        ])
    }
}

/// The message items of a commit of `names` (path, `A` / `M` / `D`): one move for a recorded
/// move whose two sides are in it, else one verb per path.
fn items(names: &[(String, u8)], touches: &BTreeMap<&str, &Touch>) -> Vec<Item> {
    let mut items = Vec::new();
    let mut moved = vec![false; names.len()];
    for (to, touch) in touches {
        let Some(from) = &touch.from else { continue };
        let under = |path: &str, root: &str| {
            path == root
                || (touch.folder
                    && path
                        .strip_prefix(root)
                        .is_some_and(|rest| rest.starts_with('/')))
        };
        let left = names.iter().any(|(p, s)| *s == b'D' && under(p, from));
        let landed = names.iter().any(|(p, s)| *s != b'D' && under(p, to));
        if left && landed {
            for (i, (path, status)) in names.iter().enumerate() {
                moved[i] |= under(path, to) || (*status == b'D' && under(path, from));
            }
            items.push(Item::Move(from.clone(), to.to_string()));
        }
    }
    for ((path, status), moved) in names.iter().zip(&moved) {
        if !moved {
            items.push(match status {
                b'A' => Item::Create(path.clone()),
                b'D' => Item::Delete(path.clone()),
                _ => Item::Update(path.clone()),
            });
        }
    }
    items
}
