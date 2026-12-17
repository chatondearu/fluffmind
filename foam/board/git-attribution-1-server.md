---
title: "feat(server): per-author snapshot commits, generated messages, quiet idle windows"
status: in-progress
priority: P1
updated: 2026-12-17
github_issue: 364
---

Epic: [[epic-git-attribution]] · PRD [[../prd/PRD-053-git-snapshot-attribution|PRD-053]] (A1, A2,
A5/Q2, Q2-bis a, Q1, Q3 a, Q4 a) · ADR [[../decisions/ADR-035-snapshot-attribution|ADR-035]] · Plan
[[../plans/PLAN-053-git-snapshot-attribution|PLAN-053]] § snap-1. Size L.

PRD-053 G1 a–G4 a (maintainer, 2026-12-16): unattributed paths commit as the instance; solo
uses the repository's identity before a pseudonym; pseudonym `Adjective Animal NNNN` with
`<slug>@users.noreply.fluffmind.invalid`; committer `FluffMind (<host label>)
<<instance id>@fluffmind.invalid>`.

R1 a (2026-12-17): remote commits come in only when nothing is pending, and never with a conflict
in the vault (ADR-035 § 4a).

## Goal

A vault's snapshots commit one group per author, after that author's pause, with a generated
message and trailers, and never with an account email.

## Scope

- `server.rs`: `Actor { user, via }` on `VaultEvent`, passed by every emit helper from the
  caller (`Member`, `SoloSession`, `AgentAuth`, device session); `send_quiet` →
  `Snapshotter::touched(actor, change)`. Folder create / delete (`api.rs`, today `tree` with no
  id) and folder moves pass their folder path; `emit_from_sync` passes the `Instance` actor (its
  own idle timer).
- `snapshot.rs`: attribution map (path → last author, other authors, via, kind, move source,
  folder flag), per-author 5 min idle timer, 30 s pause after 1 h of continuous writes (durations
  overridable in tests). Run scopes (PLAN-053 § snap-1): `Due` (timers, GitHub periodic check:
  idle groups only), `All` (Snapshot now, Check now, Apply, claim), shutdown (`All` commits, no
  network). One commit per group: paths ∩ `git status`, `:(literal)` pathspecs, `git add -A --
  <paths>`, `git commit --author … -F - -- <paths>`, committer env; then the dirty paths nobody
  recorded → one commit authored by the instance (G1 a).
- Remote side (PRD-053 R1 a, ADR-035 § 4a): fetch every run; remote not moved → push at once;
  moved → wait until nothing is pending, then replace `git rebase` with the in-memory replay
  (`merge-tree --write-tree --merge-base`, `commit-tree`, then `read-tree -m -u` +
  `update-ref` only when every commit merged cleanly); a conflict changes nothing (`diverged`);
  `git` < 2.40 → no replay, `diverged` "update Git". Same for GitHub `auto`, Apply and the claim.
  The checkout is journaled with recovery at failure and at vault open (ADR-035 § 4b).
- Groups: each changed path belongs to its most specific pending entry (file, else deepest
  folder); status paths stripped of `--show-prefix`; an empty group skipped.
- Status: `pending` while a path waits for its commit or a commit for its push (`notify` before
  Apply included); `saves` / `covered` go.
- `snapshot/message.rs` (pure): subject, body, `Fluffmind-Vault:`, `Fluffmind-Via:`,
  `Co-authored-by:`.
- Migration: table `git_identity` (`NULL` user = solo owner); identity = profile field, then
  (solo) the repository's `user.name` / `user.email`, else a pseudonym + noreply email generated
  at first need (G2–G4); committer env from the instance id and host label (G3).
- SSE `reason: "snapshot"` after every run. (The 10 s gap on `POST /api/sync/snapshot` is
  snap-3's.)

## Acceptance

- [ ] Two users editing different notes → two commits, each `--author` = that user's identity,
      committer = the instance; one shared note → one commit by its last author with
      `Co-authored-by:` the other.
- [ ] An agent token write → author = the token's owner, `Fluffmind-Via: agent <token name>`; a
      device write → `Fluffmind-Via: device <label>`; a browser write → `web`.
- [ ] A move commits the move and its link rewrites together, `Move a → b` in the subject.
- [ ] No commit while an author keeps writing within 5 min, the GitHub periodic check included;
      after 1 h of writes, a 30 s pause commits; Snapshot now, Check now, Apply and Claim writer
      commit every group; shutdown commits every group without fetching or pushing.
- [ ] A file staged in an enclosing repository never enters a commit; a note created then
      deleted before the commit, an ignored path and a name holding `[` or `*` neither fail the
      group nor take another author's file.
- [ ] A folder delete and a folder move are authored by whoever made them; a sync-engine pull
      into a quiet vault is committed after 5 min, authored by the instance.
- [ ] Status `pending` while one of two groups waits, and while commits are not pushed;
      `clean` only after both.
- [ ] Remote moved while one author still writes → nothing brought in, status pending; the last
      commit brings it in and pushes. Remote not moved → pushed at once.
- [ ] A conflicting remote commit (sync vault, GitHub `auto`, `notify` + Apply, a claim) →
      `diverged`; HEAD, index and every file byte-identical; no `<<<<<<<` in any file at any time
      (the watcher sees no change). A fake `git --version` below 2.40 → `diverged`, update message.
- [ ] Journaled checkout (ADR-035 § 4b): a failing `update-ref` and a checkout cut half-way are
      rolled forward (on the spot and at the next start) before any commit, and the remote's
      files are never committed as the instance; a file edited in between → status `error`,
      journal kept, no commit on that vault. A root local commit → `diverged`; a commit already
      upstream is dropped.
- [ ] Bob creates folder `x`, Alice writes `x/a.md`, Bob idles first → Bob's commit holds `x`'s
      other changes, never `x/a.md` (most specific entry wins). An empty group → no commit. A
      vault inside a project repository (`foam/`) → commits authored by their users (status
      paths' `--show-prefix` stripped).
- [ ] `git log` never contains an account email; a pseudonym (`Quiet Otter 4821` form,
      `…@users.noreply.fluffmind.invalid`) stays the same across restarts.
- [ ] A file written outside the app → a commit authored by `FluffMind (<host label>)`; a solo
      vault whose repo sets `user.name` / `user.email` → that identity.
- [ ] `/api/events` sends `snapshot` after every run.
- [ ] GitHub / `sync` vaults: push, writer marker, `diverged`, tree caps unchanged
      (`tests/github_vault.rs`, `tests/single_writer.rs` green).
- [ ] Root `AGENTS.md` snapshot paragraph updated; `cargo fmt --check`, `clippy -D warnings`,
      `cargo test`, `pnpm run parity` green.
