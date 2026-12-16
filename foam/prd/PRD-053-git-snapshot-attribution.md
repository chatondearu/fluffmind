# PRD-053 — Git snapshot attribution and quiet commits

- **Status**: approved (maintainer, 2026-12-16: A1, A2, A5/Q2, Q2-bis a, Q1, Q1-bis a, Q3 a, Q4 a, A6, G1 a–G4 a; 2026-12-17: R1 a, R2 a; no open question)
- **GitHub**: [#363](https://github.com/chatondearu/fluffmind/issues/363) (cards #364, #365, #366)
- **Date**: 2026-12-16
- **Tags**: #product #git #sync #team
- **ADR**: [[../decisions/ADR-035-snapshot-attribution|ADR-035]] (amends [[../decisions/ADR-021-rust-core-single-binary|ADR-021]] § 4)
- **Plan**: [[../plans/PLAN-053-git-snapshot-attribution|PLAN-053]]
- **Board**: [[../board/epic-git-attribution|epic-git-attribution]]
- **Builds on**: [[PRD-043-rust-core|PRD-043]] (R3 snapshots), [[PRD-052-agents-through-fluffmind|PRD-052]]
  (agents write a vault the owner also edits; ADR-034 single Git writer)

## Problem

A vault with Git snapshots on (`git = "commit" | "sync"`, or a GitHub vault) commits every change
after 2 minutes without a save (`snapshot.rs` `DEFAULT_IDLE`). Every commit:

- has the message `fluffmind snapshot` (`COMMIT_MESSAGE`), whatever changed;
- carries one Git identity (the repository's, or the one the binary sets when it has none), so
  every member, every agent and the owner look like the same person;
- holds everything every author changed since the last one;
- can land in the middle of a sentence: 2 minutes of reading or thinking is enough to commit a
  half-written paragraph.

The history says nothing about who changed what, through which path (app, agent, device), and it
is noisy. A team cannot review or blame it; a project repo whose `foam/` is a vault (PRD-052)
gets commits nobody can read.

## Goals

- [ ] One commit per author: each commit names the person who made the change (`--author`); the
      FluffMind instance is the committer.
- [ ] A readable commit message generated from the change set, plus machine trailers saying the
      vault and the path the change came through. No LLM.
- [ ] Never commit while an author is still writing: a commit waits until that author is idle.
- [ ] A person can choose the identity their commits carry (e.g. their GitHub noreply address);
      without one, a stable pseudonym, never their account email.
- [ ] The app shows as soon as a change is on disk but not yet committed / pushed, and lets the
      user sync it now.

## Non-goals

- Rewriting pushed history; squashing commits before a push.
- Verified GitHub identity through OAuth (Q1-bis b): later, deferred card
  [[../board/git-identity-github-oauth|git-identity-github-oauth]].
- Version history, restore, trash (topic B): a separate PRD.
- Signing commits (GPG / SSH signatures).
- Attribution for vaults without Git snapshots (nothing to attribute).

## Users & scenarios

| Persona | Scenario |
| ------- | -------- |
| Team member | Edits three notes over 20 minutes, stops: 5 minutes later one commit, author = their profile identity, `Update a.md, b.md, create c.md`. |
| Two members | Alice edits `plan.md`, Bob edits `plan.md` after her: one commit by Bob with `Co-authored-by: Alice …`; Alice's other files are in her own commit. |
| Agent owner | A coding agent with Alice's token moves a card: commit author Alice, trailer `Fluffmind-Via: agent claude-laptop`. |
| Solo owner | Same as a member: one author, generated messages, commits only after a pause. |
| Long writing session | Writes non-stop for over an hour: the first pause of 30 s or more commits what is on disk. |
| Anyone | Sees "Modified, not synced" in the sidebar right after a save; clicks it to commit (and push) now. |

## Decisions (maintainer, 2026-12-16)

- **A1 One commit per author.** Between snapshots the server records each changed path → its last
  author (the session's user in team mode; the token's owner for an agent; the owner in solo; a
  device credential's account). At snapshot time it groups the paths by author and makes one
  commit per group: `--author` = that author's identity, committer = the FluffMind instance. A path
  touched by several authors since the last commit goes in its last author's commit with a
  `Co-authored-by:` trailer per other author.
- **Q1 Author identity.** The identity the user set in their profile (Q1-bis a: a free, unverified
  field in Settings → Account: name + email, e.g. `…@users.noreply.github.com`); otherwise a random
  pseudonym generated once and stored on the user, with a noreply email derived from it. Never the
  account email. Q1-bis b (verified through GitHub OAuth): later.
- **A2 Generated message.** Built from the change set (`Update notes/a.md, create b.md`,
  `Move docs/a → archive/a`, `Delete x.md`), plus trailers `Fluffmind-Vault: <vault id>` and
  `Fluffmind-Via: web | agent <token name> | device <device label>`. No LLM.
- **Q2 / A5 Quiet commits.** Per-author idle window of 5 minutes, reset by every write of that
  author: an author's changes are never committed mid-typing. **Q2-bis a:** after 1 hour of
  continuous activity, commit at the author's first pause of 30 s or more.
- **Q3 a Agents.** An agent's write is authored by the human who owns its token, with
  `Fluffmind-Via: agent <token name>`.
- **Q4 a Solo.** Solo mode uses the same logic (one author, generated messages, idle windows).
- **A6 UI.** As soon as a file is written but not committed (or not pushed), the Git status
  indicator says "Modified, not synced"; clicking it runs a sync now (`POST /api/sync/snapshot`,
  at most once per 10 s). English and French, DESIGN.md tokens, AGENTS.md parity rules.
- Never rewrite pushed history; no pre-push squash.
- **G1 a Unattributed changes.** A dirty path no write recorded (a file edited outside the app,
  a sync-engine pull, a path whose attribution a crash lost) is committed with the instance
  identity as author and committer, with a generated message like any group.
- **G2 a Solo repository identity.** In solo mode, with no profile identity set, the repository's
  own `user.name` / `user.email` (its `.git/config`) is the owner's identity before a pseudonym.
- **G3 a Noreply email and committer.** A pseudonym's email is
  `<slug>@users.noreply.fluffmind.invalid` (`<slug>` from the pseudonym, lowercase, `-`); the
  committer (and the author of G1 commits) is `FluffMind (<host label>)
  <<instance id>@fluffmind.invalid>` (`.invalid` never resolves).
- **G4 a Pseudonym format.** `Adjective Animal NNNN`, e.g. `Quiet Otter 4821`.
- The 10 s gap on `POST /api/sync/snapshot` is added in the status card (snap-3).
- **R1 a Remote moved while someone writes (2026-12-17).** Fetch on every run. When the remote
  has not moved, push the new commits at once. When it moved, bring its commits in (rebase) only
  once no change is pending (nobody mid-writing, tree clean); until then the status stays "not
  synced". **Condition: a rebase never leaves a Git conflict in the vault** — no conflict marker
  ever reaches a note, not even for a moment. How (ADR-035 § 4a): the local commits are replayed
  on the remote branch in memory (`git merge-tree --write-tree`, one commit at a time, then
  `git commit-tree`), without touching the work tree; only a replay that merged every commit
  cleanly moves the branch and updates the files (a checkout of the result onto the clean tree),
  and that checkout is journaled (ADR-035 § 4b): if it is cut short (disk full, crash, timeout)
  or the branch move fails, it is finished on the spot or at the next start before anything is
  committed; if a file was edited in between, nothing is touched or committed and the status asks
  for attention — a half update is never committed.
  A replay that meets a conflict stops before anything changed: files, branch and index stay as
  they were, nothing is pushed, status `diverged` ("Local and remote changes conflict: local
  commits kept"), as today's message. A host `git` too old for in-memory merges (`merge-tree
  --write-tree --merge-base`, Git 2.40+) never rebases automatically: status `diverged` with
  "Update Git to 2.40 or later to bring remote changes in"; commits stay local, nothing is lost.
- **R2 a Status row click (2026-12-17).** The row is a "sync now" button only while it shows
  Git's own state, Git snapshots are on and the user can write the vault; otherwise (a sync-target
  summary such as "1 conflict", Git off, a reader) it stays today's link to Settings → Vault →
  Synchronisation.

## Requirements

### Functional

- [ ] F1 Every write that emits a vault event (note, folder, attachment, move with its link
      rewrites, board, template create, agent tools, MCP, `/core/v1`) records its paths with an
      author and a "via" (web, agent + token name, device + label).
- [ ] F2 A snapshot commits each author group on its own (`git add -A` and `git commit --author`
      both with the group's literal pathspecs, filtered by `git status`), the committer being the
      instance identity; trailers as A1 / A2. Nothing outside the group (another author's file, a
      file staged in an enclosing repository) ever enters the commit. Folder create, delete and
      move are recorded with their folder path.
- [ ] F3 Message: verbs per path (create, update, delete, move `a → b`), sorted by path, the
      first 3 named then `and N more`; subject ≤ 72 characters; the full list in the body when cut.
- [ ] F4 Timing: a group is committed when its author has been idle 5 min, or, after 1 h of
      continuous writes, at their first 30 s pause; a GitHub vault's periodic check commits only
      such idle groups. The explicit actions ("Sync now" / Snapshot now, Check now, Apply, Claim
      writer) commit every group at once. A server shutdown (window close, Ctrl+C, service stop)
      commits every pending group first, with no network call; the next run pushes. Sync-engine
      pulls are authored by the instance with their own idle window (G1).
- [ ] F5 Identity: a profile field per user (name + email, free, unverified, validated as an email
      address); otherwise (solo: the repository's identity first, G2) a pseudonym + noreply email
      generated at first need and stored (G3, G4); the solo owner has the same.
- [ ] F6 Status: `pending` from the first write until every path is committed **and** pushed
      (snapshots that push; `notify` mode before Apply included); the UI refreshes it on vault
      events and after a snapshot (new SSE `reason: "snapshot"`); click → sync now per R2, 10 s
      gap (429 + `retryAfter`).
- [ ] F8 No Git conflict marker ever appears in a vault file (R1 a): remote commits come in only
      through a conflict-free in-memory replay; a conflict leaves everything as it was; an
      interrupted checkout is finished or held, never committed half-done.
- [ ] F9 A folder create, delete or move never commits another author's file under that folder:
      each path belongs to its most specific pending entry.
- [ ] F7 GitHub vaults, `sync` vaults, the writer marker (ADR-034 § 5), the tree caps (ADR-026 § 7)
      and the `diverged` / `foreign-writer` handling keep working per commit group; a remote that
      moved while another author is still writing follows R1.

### Non-functional

- [ ] No author email (account email) ever reaches a commit unless the user typed it in the
      profile field.
- [ ] The attribution map is bounded (paths of one vault since the last commit) and lost only on
      a crash (then the files commit as the instance, G1).
- [ ] Commit, add and push keep `snapshot::git_command`'s hardening (no global config, fixed
      transports); author strings are passed as arguments, never through a shell, and stripped
      of control characters and `<>` in names.

## Related project memory

- ADRs: [[../decisions/ADR-021-rust-core-single-binary|ADR-021]] § 4 (snapshots),
  [[../decisions/ADR-024-github-vault-deploy-keys|ADR-024]] (GitHub vaults),
  [[../decisions/ADR-034-agents-through-fluffmind-single-git-writer|ADR-034]] § 5 (single writer),
  [[../decisions/ADR-035-snapshot-attribution|ADR-035]] (this change)
- Code: `crates/fluffmind-server/src/snapshot.rs`, `server.rs` (`AppState::send_quiet` →
  `Snapshotter::touched`), `api.rs` (`snapshot_now`), `apps/web/app/components/VaultSidebar.vue`
  (status row), `composables/useVaults.ts` (`useSnapshotStatus`)

## What the indicator shows today (A6 check, 2026-12-16)

The sidebar footer row (`VaultSidebar.vue`, `data-testid="snapshot-status"`, parity item
`shell.footer`) shows a tone dot and `sync.snapshot.*` ("Snapshot saved", "Snapshot pending", …).
It sums up Git **and** the vault's sync targets (`syncSummary`: e.g. "1 conflict", read by
`e2e/parity/sync.spec.ts`), shows "Snapshots off" when Git is off, and readers see it too.
It reads `GET /api/sync-status` **once, on mount**: a later save never turns it to pending, and a
snapshot never turns it back to saved until a reload. Clicking it opens Settings → Vault →
Synchronisation. `POST /api/sync/snapshot` ("Snapshot now" in the palette and Settings) has **no**
rate limit today; only a GitHub vault's Check now / Apply have the 10 s `manual_slot`.

## Open questions

None. G1–G4 answered 2026-12-16, R1–R2 2026-12-17 (§ Decisions).

## Success metrics

- A team vault's `git log` names one person per commit and the path it came through.
- No commit in a test session splits a paragraph being typed (5 min idle).

## Implementation pointer

[[../plans/PLAN-053-git-snapshot-attribution|PLAN-053]]; cards on
[[../board/epic-git-attribution|epic-git-attribution]].
