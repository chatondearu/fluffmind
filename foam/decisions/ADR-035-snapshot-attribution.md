# ADR-035 — Snapshots commit per author, after each author's pause

- **Status**: proposed (decisions by the maintainer 2026-12-16, [[../prd/PRD-053-git-snapshot-attribution|PRD-053]] § Decisions; accepted when snap-1 ships)
- **Date**: 2026-12-16
- **Tags**: #architecture #git #sync #team
- **PRD / plan**: [[../prd/PRD-053-git-snapshot-attribution|PRD-053]], [[../plans/PLAN-053-git-snapshot-attribution|PLAN-053]]
- **Amends**: [[ADR-021-rust-core-single-binary|ADR-021]] § 4 (one debounced snapshot of everything
  with one identity → one commit per author after that author's pause)
- **Amends also**: [[ADR-024-github-vault-deploy-keys|ADR-024]] § 4 and ADR-021 § 4's `pull
  --rebase`: remote commits come in through a conflict-free in-memory replay, only while no change
  is pending (§ 4a)
- **Unaffected**: ADR-024's deploy key and update modes,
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
   create, delete or move records the folder path; a changed path belongs to the most specific
   pending entry naming it, so a folder entry never takes a path another entry — a file, or a
   deeper folder — names: Bob's new folder `x` never commits Alice's `x/a.md`) and runs, per group, `git add -A -- <paths>`
   then `git commit --author "<name> <email>" -- <paths>`: literal pathspecs (`:(literal)`),
   intersected with `git status` first, and a pathspec on the commit too, so nothing staged in an
   enclosing repository is ever committed. The committer is the instance (`GIT_COMMITTER_NAME` /
   `_EMAIL` in the child's environment, never the global config). A path touched by several authors goes in its last author's commit with
   `Co-authored-by:` trailers. Sync-engine pulls are recorded under the instance as their author
   (with its own idle timer); dirty paths nobody recorded (edits outside the app, a crash) are
   committed at the end of each run, authored by the instance (PRD-053 G1 a). The map does not
   survive a restart: when a vault opens (after § 4b recovery) with uncommitted paths or unpushed
   commits, a run starts at once, committing those paths as the instance and pushing (maintainer,
   2026-12-17). Not on a vault edit, which hands the pending map over. Snapshot commits are never
   signed (`--no-gpg-sign`): a signing failure would commit nothing.
3. **Generated message + trailers.** The subject lists verbs and paths (`Update a.md, create
   b.md`, `Move docs/a → archive/a`, first 3 then `and N more`, ≤ 72 characters); trailers
   `Fluffmind-Vault:` and `Fluffmind-Via:`, then `Co-authored-by:`. No LLM, no network.
4. **Per-author pause.** Each author has a 5-minute idle timer reset by each of their writes; its
   expiry commits that author's group. After 1 hour of continuous writes the next pause of 30 s
   commits it. A timer and a GitHub vault's periodic check commit only idle authors' groups; the
   explicit actions (Snapshot now with its 10 s gap, Check now, Apply, Claim writer) commit every
   group; server shutdown commits every group without any network call. Then a `sync` / GitHub
   vault fetches once per run; when the remote has not moved it pushes at once; when it moved it
   brings the remote commits in only once no change is pending (PRD-053 R1 a), as § 4a.

4a. **Bringing remote commits in never conflicts in the vault.** The `git rebase` of R3 (which
   writes conflict markers into files until `rebase --abort`, where the watcher, the index and
   open editors can see them) is replaced by an in-memory replay: for each local commit `C` not
   on `origin/<branch>` (oldest first, `rev-list --reverse`), `git merge-tree --write-tree
   --merge-base=<C^> <onto> <C>`; exit 1 (conflict) stops the replay; else `git commit-tree
   <tree> -p <onto>` with `C`'s author, date and message (committer = the instance) becomes the
   next `onto`; a replayed tree equal to its `onto`'s (the change is already upstream) is
   dropped, as rebase does. A local root commit (no `C^`: a `git_init` vault meeting a remote
   with its own first commit) stops the replay: `diverged`, "unrelated histories". A conflict
   stops the replay with nothing changed: status `diverged`, nothing pushed. A host `git` older
   than 2.40 (no `merge-tree --merge-base`) never brings remote commits in automatically:
   `diverged` with an "update Git" message. The tree caps (`check_tree`) are checked on the result
   before the checkout; GitHub `notify` mode runs the same replay on Apply. No local commit (a
   plain fast-forward) is the same path with nothing to replay.

4b. **The checkout is journaled: all or nothing.** Writing the files (`read-tree -m -u`) is not
   atomic (disk full, a permission error, a crash, the `GIT_TIMEOUT` kill), and `update-ref` can
   fail after it. So, under the vault write lock, with no pending change:
   1. `HEAD` must still be the `<old>` the replay started from (a commit made outside the app
      meanwhile: stop, try again next run).
   2. Write the journal `<git dir>/fluffmind-replay` (`git rev-parse --git-path`: never in the
      work tree, never committed): `<old> <onto>`, synced.
   3. `git read-tree -m -u <old> <onto>` (refuses before writing anything if a file differs from
      `<old>`), then `git update-ref HEAD <onto> <old>`, then delete the journal.
   4. **Recovery** runs on any failure of step 3, and at vault open before anything else (no
      snapshot, no commit, no watcher-triggered work first). With the journal present, for every
      path `git diff-tree -r --name-only <old> <onto>` names (the only paths step 3 can touch),
      the file must hold its `<old>` content or its `<onto>` content (absent counts when that
      side has no such path; compared by `git hash-object`). If every path does: roll forward —
      remove a stale `index.lock` left by our own killed child; for those paths only, set the
      index entry to `<onto>`'s (`git update-index --index-info` from `git ls-tree <onto>`,
      `--force-remove` where `<onto>` has none: every other index entry, an enclosing
      repository's staged files included, is kept), then `git checkout-index -f -- <paths>`
      (only paths already verified to hold `<old>` or `<onto>` content are written, so no edit
      is ever overwritten) and remove the ones `<onto>` has not; `update-ref HEAD <onto>` (from
      `<old>` or already `<onto>`); delete the journal. `HEAD` at neither `<old>` nor `<onto>`
      counts as a third content. If any path
      holds a third content (edited while the process was down): touch nothing, keep the journal,
      status `error` "An interrupted update needs attention: <paths>", and no snapshot commits on
      that vault (G1's instance commit included) until it is resolved — so a half state is never
      turned into history.
   Today's `rebase` has the same gap; this replaces it.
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
| `git rebase --autostash` while authors are pending (R1 b) | A conflict with a stashed edit writes markers into a note someone has open. |
| Commit every group when the remote moved (R1 c) | Commits mid-typing (breaks A5). |
| Keep `git rebase` and `--abort` on conflict | Markers sit in the files between the two calls, visible to the watcher, index and editors (maintainer condition, 2026-12-17). |
| `git replay` | Experimental in Git; the version floor would be higher still. |
| `git add -A` + commit of the whole subtree per group | Takes other authors' files and, without a commit pathspec, an enclosing repository's staged files. |

## Consequences

- **Positive**: a readable, blameable history; agent changes visible as such; no half sentences.
- **Negative**: more commits than today (one per author per pause); a crash loses the attribution
  of uncommitted paths (they commit as the instance); a commit can wait up to 5 min after the last write (65 min worst case
  under continuous typing without a 30 s pause); remote changes wait while anyone writes; a host
  `git` older than 2.40 no longer brings remote commits in automatically.
- **Constraint**: every new write route must emit its event with an actor (route-table tests
  check it); author strings are arguments, sanitized (no control characters, no `<` `>` in names).

## References

- `crates/fluffmind-server/src/snapshot.rs` (`touched`, `DEFAULT_IDLE`, `COMMIT_MESSAGE`,
  `git_command`), `server.rs` (`send_quiet`), `api.rs` (`snapshot_now`), `auth.rs` (`user`,
  `agent_token`, `session` tables)
- [[../board/epic-git-attribution|epic-git-attribution]]
