# ADR-035 — Snapshots commit per author, after each author's pause

- **Status**: proposed (decisions by the maintainer 2026-12-16, [[../prd/PRD-053-git-snapshot-attribution|PRD-053]] § Decisions; accepted when snap-1 ships)
- **Date**: 2026-12-16
- **Tags**: #architecture #git #sync #team
- **PRD / plan**: [[../prd/PRD-053-git-snapshot-attribution|PRD-053]], [[../plans/PLAN-053-git-snapshot-attribution|PLAN-053]]
- **Amends**: [[ADR-021-rust-core-single-binary|ADR-021]] § 4 (one debounced snapshot of everything
  with one identity → one commit per author after that author's pause)
- **Unaffected**: [[ADR-024-github-vault-deploy-keys|ADR-024]] (deploy key, update modes; when the
  rebase runs follows PRD-053 R1),
  [[ADR-034-agents-through-fluffmind-single-git-writer|ADR-034]] § 5 (single writer, marker: per
  push, unchanged), [[ADR-026-vault-attachments|ADR-026]] § 7 (tree caps: counted per commit)

## Context

ADR-021 § 4 made Git an optional, debounced per-vault snapshot. `snapshot.rs` runs it 2 minutes
after the last save of anyone (`DEFAULT_IDLE`), with `git add -A`, the message `fluffmind
snapshot` and one identity (the repository's, or one the binary sets). In a team vault, or a vault
that agents also write (PRD-052), the history cannot say who changed what or how, and a 2-minute
pause commits half-written text.

## Decision

1. **Attribution at write time.** Every write that reaches `AppState::send_quiet` carries an
   *actor*: the author (a user id, `None` = the solo owner) and a *via* (`web`, `agent <token
   name>`, `device <label>`). `Snapshotter::touched` records, per vault and until the path is
   committed, path → last author, the set of other authors, the via and the change kind (create,
   update, delete, move from). The map lives in memory.
2. **One commit per author.** A snapshot groups the recorded paths by last author (a folder
   create, delete or move records the folder path) and runs, per group, `git add -A -- <paths>`
   then `git commit --author "<name> <email>" -- <paths>`: literal pathspecs (`:(literal)`),
   intersected with `git status` first, and a pathspec on the commit too, so nothing staged in an
   enclosing repository is ever committed. The committer is the instance (`GIT_COMMITTER_NAME` /
   `_EMAIL` in the child's environment, never the global config). A path touched by several authors goes in its last author's commit with
   `Co-authored-by:` trailers. Sync-engine pulls are recorded under the instance as their author
   (with its own idle timer); dirty paths nobody recorded (edits outside the app, a crash) are
   committed at the end of each run, authored by the instance (PRD-053 G1 a).
3. **Generated message + trailers.** The subject lists verbs and paths (`Update a.md, create
   b.md`, `Move docs/a → archive/a`, first 3 then `and N more`, ≤ 72 characters); trailers
   `Fluffmind-Vault:` and `Fluffmind-Via:`, then `Co-authored-by:`. No LLM, no network.
4. **Per-author pause.** Each author has a 5-minute idle timer reset by each of their writes; its
   expiry commits that author's group. After 1 hour of continuous writes the next pause of 30 s
   commits it. A timer and a GitHub vault's periodic check commit only idle authors' groups; the
   explicit actions (Snapshot now with its 10 s gap, Check now, Apply, Claim writer) commit every
   group; server shutdown commits every group without any network call. Then a `sync` / GitHub
   vault fetches, rebases and pushes once per run as PRD-053 R1 says (another author's files may
   still be modified, and the rebase refuses a dirty tree).
5. **Identity.** A user's commit identity is the profile field they set (free, unverified); for
   the solo owner then the repository's `user.name` / `user.email`; else a pseudonym
   (`Adjective Animal NNNN`) with `<slug>@users.noreply.fluffmind.invalid`, generated once and
   stored in `fluffmind.db`. The committer is `FluffMind (<host label>)
   <<instance id>@fluffmind.invalid>`. The account email is never used (PRD-053 G2–G4).
6. **Status.** `pending` while any path waits for its commit or any commit waits for its push
   (`notify` mode before Apply included); `clean` only when neither holds. A snapshot emits an
   SSE `snapshot` event so the UI refreshes.

## Alternatives considered

| Alternative | Why rejected |
| ----------- | ------------ |
| One commit of everything with `Co-authored-by:` for all | History still cannot blame a change on one person (maintainer A1). |
| The account email as the author | Leaks an address the user never chose to publish (Q1). |
| LLM-written messages | Needs a model and the network for a local feature; non-deterministic (A2). |
| Global debounce kept at 2 min | Commits mid-sentence; one active author delays everybody's commit (Q2). |
| Squash before push / rewrite history | Out of scope: pushed history is never rewritten. |
| Verified GitHub identity (OAuth) now | Later (Q1-bis b); needs a GitHub app or OAuth client. |
| Persist the attribution map in SQLite | A write per save for a crash-only gain; shutdown already commits every group. |
| `git add -A` + commit of the whole subtree per group | Takes other authors' files and, without a commit pathspec, an enclosing repository's staged files. |

## Consequences

- **Positive**: a readable, blameable history; agent changes visible as such; no half sentences.
- **Negative**: more commits than today (one per author per pause); a crash loses the attribution
  of uncommitted paths (they commit as the instance); a commit can wait up to 5 min after the last write (65 min worst case
  under continuous typing without a 30 s pause).
- **Constraint**: every new write route must emit its event with an actor (route-table tests
  check it); author strings are arguments, sanitized (no control characters, no `<` `>` in names).

## References

- `crates/fluffmind-server/src/snapshot.rs` (`touched`, `DEFAULT_IDLE`, `COMMIT_MESSAGE`,
  `git_command`), `server.rs` (`send_quiet`), `api.rs` (`snapshot_now`), `auth.rs` (`user`,
  `agent_token`, `session` tables)
- [[../board/epic-git-attribution|epic-git-attribution]]
