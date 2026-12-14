//! The three-way planner (PRD-050 § Change detection, ADR-031 § 2.4): a pure function from the
//! local listing, the remote listing and `sync_state` to the actions of one run, one column of
//! PRD-050's table per mode.
//!
//! *L* is the local file against the stored `local_hash`, *R* the remote entry against the stored
//! `remote_tag` (opaque, compared for equality only). Paths match on `key` (NFC, case-folded where
//! the vault folds case).

use std::collections::{BTreeMap, HashMap};

use super::Tag;
use crate::config::SyncMode;

/// A local move is paired only for files at least this big (ADR-031 § 2.4 condition 2).
pub const MOVE_FLOOR: u64 = 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Local {
    pub path: String,
    pub hash: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remote {
    pub path: String,
    pub tag: Tag,
    pub size: u64,
}

/// A `sync_state` row: both sides at the last sync.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Synced {
    pub path: String,
    pub hash: String,
    pub tag: Tag,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Upload the local file (`hash`) to `remote`; `if_match`: the tag it must replace.
    Push {
        local: String,
        remote: String,
        hash: String,
        if_match: Option<Tag>,
    },
    /// Download `remote` (`tag`, `size`) into `local`, which must still hold `expect` (`None`:
    /// absent).
    Pull {
        local: String,
        remote: String,
        tag: Tag,
        size: u64,
        expect: Option<String>,
    },
    /// Both sides changed, or both are new (two-way only): the engine compares the bytes; equal
    /// is recorded, different keeps the local file and writes the remote one as a conflict copy.
    Conflict {
        local: String,
        remote: String,
        hash: String,
        tag: Tag,
        size: u64,
    },
    /// Delete the remote copy (mass-delete guard); the state row `state` goes.
    DeleteRemote {
        remote: String,
        if_match: Option<Tag>,
        state: String,
    },
    /// Delete the local file if it still holds `expect` (mass-delete guard).
    DeleteLocal {
        local: String,
        expect: String,
        state: String,
    },
    /// Gone on both sides: drop the state row.
    Forget { state: String },
    /// A local move (Q3a), under every condition of ADR-031 § 2.4: one remote rename that never
    /// replaces `to`. Should it fail, the engine pushes `to` and deletes `from`.
    Rename {
        from: String,
        from_tag: Tag,
        state: String,
        to: String,
        hash: String,
    },
}

impl Action {
    /// A delete the mass-delete guard counts (Q2a).
    pub fn deletes(&self) -> bool {
        matches!(self, Self::DeleteRemote { .. } | Self::DeleteLocal { .. })
    }
}

/// The actions of one run. `rename`: the backend can move without replacing (`Caps`).
pub fn plan(
    mode: SyncMode,
    local: &[Local],
    remote: &[Remote],
    state: &[Synced],
    key: impl Fn(&str) -> String,
    rename: bool,
) -> Vec<Action> {
    let local: BTreeMap<String, &Local> = local.iter().map(|l| (key(&l.path), l)).collect();
    let remote: BTreeMap<String, &Remote> = remote.iter().map(|r| (key(&r.path), r)).collect();
    let state: BTreeMap<String, &Synced> = state.iter().map(|s| (key(&s.path), s)).collect();
    let mut actions = Vec::new();
    let mut paired: Vec<String> = Vec::new();

    // Local moves (ADR-031 § 2.4): a state path gone locally and a new local path, one each,
    // sharing a hash.
    let mut gone: HashMap<&str, Vec<&String>> = HashMap::new();
    for (k, s) in &state {
        if !local.contains_key(k) {
            gone.entry(s.hash.as_str()).or_default().push(k);
        }
    }
    let mut new: HashMap<&str, Vec<&String>> = HashMap::new();
    for (k, l) in &local {
        if !state.contains_key(k) {
            new.entry(l.hash.as_str()).or_default().push(k);
        }
    }
    for (hash, from) in &gone {
        let (Some(to), true) = (new.get(hash), rename) else {
            continue;
        };
        let ([from], [to]) = (from.as_slice(), to.as_slice()) else {
            continue;
        };
        let (synced, moved) = (state[*from], local[*to]);
        let source_unchanged = remote.get(*from).is_some_and(|r| r.tag == synced.tag);
        if moved.size >= MOVE_FLOOR && source_unchanged && !remote.contains_key(*to) {
            actions.push(Action::Rename {
                from: remote[*from].path.clone(),
                from_tag: synced.tag.clone(),
                state: synced.path.clone(),
                to: moved.path.clone(),
                hash: moved.hash.clone(),
            });
            paired.push((*from).clone());
            paired.push((*to).clone());
        }
    }

    let mut keys: Vec<&String> = local
        .keys()
        .chain(remote.keys())
        .chain(state.keys())
        .collect();
    keys.sort();
    keys.dedup();
    for k in keys {
        if paired.contains(k) {
            continue;
        }
        let (l, r, s) = (local.get(k), remote.get(k), state.get(k));
        if let Some(action) = row(mode, l.copied(), r.copied(), s.copied()) {
            actions.push(action);
        }
    }
    actions
}

/// One row of PRD-050's table.
fn row(
    mode: SyncMode,
    l: Option<&Local>,
    r: Option<&Remote>,
    s: Option<&Synced>,
) -> Option<Action> {
    use SyncMode::{Backup, Sync};
    let push = |l: &Local, r: Option<&Remote>, s: Option<&Synced>| Action::Push {
        local: l.path.clone(),
        remote: r
            .map(|r| r.path.clone())
            .or_else(|| s.map(|s| s.path.clone()))
            .unwrap_or_else(|| l.path.clone()),
        hash: l.hash.clone(),
        if_match: r.map(|r| r.tag.clone()),
    };
    let pull = |r: &Remote, l: Option<&Local>, s: Option<&Synced>| Action::Pull {
        local: l
            .map(|l| l.path.clone())
            .or_else(|| s.map(|s| s.path.clone()))
            .unwrap_or_else(|| r.path.clone()),
        remote: r.path.clone(),
        tag: r.tag.clone(),
        size: r.size,
        expect: l.map(|l| l.hash.clone()),
    };
    let conflict = |l: &Local, r: &Remote| Action::Conflict {
        local: l.path.clone(),
        remote: r.path.clone(),
        hash: l.hash.clone(),
        tag: r.tag.clone(),
        size: r.size,
    };
    let delete_remote = |r: &Remote, s: &Synced| Action::DeleteRemote {
        remote: r.path.clone(),
        if_match: Some(r.tag.clone()),
        state: s.path.clone(),
    };
    Some(match (l, r, s) {
        (None, None, None) => return None,
        // No state: new on one side or both.
        (Some(l), None, None) => push(l, None, None),
        (None, Some(r), None) => match mode {
            Sync => pull(r, None, None),
            Backup => return None,
        },
        (Some(l), Some(r), None) => match mode {
            Sync => conflict(l, r),
            Backup => push(l, Some(r), None),
        },
        (None, None, Some(s)) => Action::Forget {
            state: s.path.clone(),
        },
        (Some(l), None, Some(s)) => {
            let same = l.hash == s.hash;
            match (same, mode) {
                // Same locally, deleted on the remote.
                (true, Sync) => Action::DeleteLocal {
                    local: l.path.clone(),
                    expect: l.hash.clone(),
                    state: s.path.clone(),
                },
                // Backup puts it back; an edit always wins over a delete.
                _ => push(l, None, Some(s)),
            }
        }
        (None, Some(r), Some(s)) => {
            let same = r.tag == s.tag;
            match (same, mode) {
                (true, _) | (false, Backup) => delete_remote(r, s),
                // Deleted here, edited there: the edit wins.
                (false, Sync) => pull(r, None, Some(s)),
            }
        }
        (Some(l), Some(r), Some(s)) => {
            let (l_same, r_same) = (l.hash == s.hash, r.tag == s.tag);
            match (l_same, r_same, mode) {
                (true, true, _) => return None,
                (false, true, _) | (_, false, Backup) => push(l, Some(r), Some(s)),
                (true, false, Sync) => pull(r, Some(l), Some(s)),
                (false, false, Sync) => conflict(l, r),
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use unicode_normalization::UnicodeNormalization;
    use SyncMode::{Backup, Sync};

    const H0: &str = "h0";
    const H1: &str = "h1";

    fn tag(t: &str) -> Tag {
        Tag(t.into())
    }

    fn local(path: &str, hash: &str) -> Local {
        Local {
            path: path.into(),
            hash: hash.into(),
            size: 10,
        }
    }

    fn remote(path: &str, t: &str) -> Remote {
        Remote {
            path: path.into(),
            tag: tag(t),
            size: 10,
        }
    }

    fn synced(path: &str, hash: &str, t: &str) -> Synced {
        Synced {
            path: path.into(),
            hash: hash.into(),
            tag: tag(t),
        }
    }

    fn same(path: &str) -> String {
        path.to_string()
    }

    fn run(mode: SyncMode, l: &[Local], r: &[Remote], s: &[Synced]) -> Vec<Action> {
        plan(mode, l, r, s, same, true)
    }

    /// The kind of each action, for the table.
    fn kinds(actions: &[Action]) -> Vec<&'static str> {
        actions
            .iter()
            .map(|a| match a {
                Action::Push { .. } => "push",
                Action::Pull { .. } => "pull",
                Action::Conflict { .. } => "conflict",
                Action::DeleteRemote { .. } => "delete-remote",
                Action::DeleteLocal { .. } => "delete-local",
                Action::Forget { .. } => "forget",
                Action::Rename { .. } => "rename",
            })
            .collect()
    }

    /// A table row: name, local, remote, state, then the actions in sync and in backup mode.
    type Row = (
        &'static str,
        Vec<Local>,
        Vec<Remote>,
        Vec<Synced>,
        &'static [&'static str],
        &'static [&'static str],
    );

    /// Every row of PRD-050's table, in both modes: (L, R, state) → (sync, backup).
    #[test]
    fn every_row_of_the_table_in_both_modes() {
        let s = || vec![synced("a.md", H0, "t0")];
        let rows: Vec<Row> = vec![
            (
                "same / same",
                vec![local("a.md", H0)],
                vec![remote("a.md", "t0")],
                s(),
                &[],
                &[],
            ),
            (
                "changed / same",
                vec![local("a.md", H1)],
                vec![remote("a.md", "t0")],
                s(),
                &["push"],
                &["push"],
            ),
            (
                "same / changed",
                vec![local("a.md", H0)],
                vec![remote("a.md", "t1")],
                s(),
                &["pull"],
                &["push"],
            ),
            (
                "changed / changed",
                vec![local("a.md", H1)],
                vec![remote("a.md", "t1")],
                s(),
                &["conflict"],
                &["push"],
            ),
            (
                "deleted / same",
                vec![],
                vec![remote("a.md", "t0")],
                s(),
                &["delete-remote"],
                &["delete-remote"],
            ),
            (
                "same / deleted",
                vec![local("a.md", H0)],
                vec![],
                s(),
                &["delete-local"],
                &["push"],
            ),
            (
                "deleted / changed",
                vec![],
                vec![remote("a.md", "t1")],
                s(),
                &["pull"],
                &["delete-remote"],
            ),
            (
                "changed / deleted",
                vec![local("a.md", H1)],
                vec![],
                s(),
                &["push"],
                &["push"],
            ),
            (
                "deleted / deleted",
                vec![],
                vec![],
                s(),
                &["forget"],
                &["forget"],
            ),
            (
                "new / —",
                vec![local("a.md", H0)],
                vec![],
                vec![],
                &["push"],
                &["push"],
            ),
            (
                "— / new",
                vec![],
                vec![remote("a.md", "t0")],
                vec![],
                &["pull"],
                &[],
            ),
            (
                "new / new",
                vec![local("a.md", H0)],
                vec![remote("a.md", "t0")],
                vec![],
                &["conflict"],
                &["push"],
            ),
        ];
        for (name, l, r, s, sync, backup) in rows {
            assert_eq!(kinds(&run(Sync, &l, &r, &s)), sync, "sync: {name}");
            let backup_plan = run(Backup, &l, &r, &s);
            assert_eq!(kinds(&backup_plan), backup, "backup: {name}");
            // Backup never reads the remote's files nor writes here.
            assert!(
                !backup_plan.iter().any(|a| matches!(
                    a,
                    Action::Pull { .. } | Action::Conflict { .. } | Action::DeleteLocal { .. }
                )),
                "backup: {name}"
            );
        }
    }

    #[test]
    fn an_edit_beats_a_delete_both_ways() {
        // Deleted here, edited there: pulled back to its path.
        let actions = run(
            Sync,
            &[],
            &[remote("a.md", "t1")],
            &[synced("a.md", H0, "t0")],
        );
        assert_eq!(
            actions,
            [Action::Pull {
                local: "a.md".into(),
                remote: "a.md".into(),
                tag: tag("t1"),
                size: 10,
                expect: None,
            }]
        );
        // Edited here, deleted there: pushed back, replacing nothing.
        let actions = run(Sync, &[local("a.md", H1)], &[], &[synced("a.md", H0, "t0")]);
        assert_eq!(
            actions,
            [Action::Push {
                local: "a.md".into(),
                remote: "a.md".into(),
                hash: H1.into(),
                if_match: None,
            }]
        );
    }

    #[test]
    fn paths_match_in_nfc_and_case_folded_where_the_vault_folds_case() {
        let folded = |p: &str| p.nfc().collect::<String>().to_lowercase();
        let nfd = "caf\u{65}\u{301}.md";
        let actions = plan(
            Sync,
            &[local("Café.md", H0)],
            &[remote(nfd, "t0")],
            &[synced("café.md", H0, "t0")],
            folded,
            true,
        );
        assert!(actions.is_empty(), "{actions:?}");
        // A case-sensitive vault tells them apart (NFC still applies).
        let nfc = |p: &str| p.nfc().collect::<String>();
        let actions = plan(
            Sync,
            &[local("Note.md", H0)],
            &[remote("note.md", "t0")],
            &[],
            nfc,
            true,
        );
        assert_eq!(kinds(&actions), ["push", "pull"]);
        let actions = plan(
            Sync,
            &[local("café.md", H0)],
            &[remote(nfd, "t0")],
            &[],
            nfc,
            true,
        );
        assert_eq!(kinds(&actions), ["conflict"]);
    }

    fn big(path: &str, hash: &str) -> Local {
        Local {
            size: MOVE_FLOOR,
            ..local(path, hash)
        }
    }

    /// ADR-031 § 2.4: a move is one rename only under all four conditions.
    #[test]
    fn a_local_move_is_one_rename_only_under_every_condition() {
        let state = [synced("old/a.md", H0, "t0"), synced("keep.md", H1, "t1")];
        let remote_now = [remote("old/a.md", "t0"), remote("keep.md", "t1")];
        let moved = [big("new/a.md", H0), big("keep.md", H1)];
        let actions = run(Sync, &moved, &remote_now, &state);
        assert_eq!(
            actions,
            [Action::Rename {
                from: "old/a.md".into(),
                from_tag: tag("t0"),
                state: "old/a.md".into(),
                to: "new/a.md".into(),
                hash: H0.into(),
            }]
        );
        // Backup mirrors moves too.
        assert_eq!(kinds(&run(Backup, &moved, &remote_now, &state)), ["rename"]);

        // The source edited on the remote: no rename; the edit is pulled back to the old path,
        // the new path pushed. Nothing lost.
        let edited = [remote("old/a.md", "t9"), remote("keep.md", "t1")];
        assert_eq!(kinds(&run(Sync, &moved, &edited, &state)), ["push", "pull"]);
        // The destination exists on the remote: no rename, a conflict per the table.
        let taken = [
            remote("old/a.md", "t0"),
            remote("keep.md", "t1"),
            remote("new/a.md", "t5"),
        ];
        assert_eq!(
            kinds(&run(Sync, &moved, &taken, &state)),
            ["conflict", "delete-remote"]
        );
        // Duplicates on either side, a tiny file, or no rename at the backend: delete + create.
        let two_new = [big("new/a.md", H0), big("new/b.md", H0), big("keep.md", H1)];
        assert_eq!(
            kinds(&run(Sync, &two_new, &remote_now, &state)),
            ["push", "push", "delete-remote"]
        );
        let two_gone = [
            synced("old/a.md", H0, "t0"),
            synced("old/b.md", H0, "t2"),
            synced("keep.md", H1, "t1"),
        ];
        let remote_two = [
            remote("old/a.md", "t0"),
            remote("old/b.md", "t2"),
            remote("keep.md", "t1"),
        ];
        assert_eq!(
            kinds(&run(Sync, &moved, &remote_two, &two_gone)),
            ["push", "delete-remote", "delete-remote"]
        );
        let tiny = [local("new/a.md", H0), big("keep.md", H1)];
        assert_eq!(
            kinds(&run(Sync, &tiny, &remote_now, &state)),
            ["push", "delete-remote"]
        );
        let no_rename = plan(Sync, &moved, &remote_now, &state, same, false);
        assert_eq!(kinds(&no_rename), ["push", "delete-remote"]);
    }
}
