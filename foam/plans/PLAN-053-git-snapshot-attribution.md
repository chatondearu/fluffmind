# PLAN-053 — Git snapshot attribution and quiet commits

- **Status**: draft (ready to implement: every question answered 2026-12-16)
- **PRD**: [[../prd/PRD-053-git-snapshot-attribution|PRD-053]]
- **ADR**: [[../decisions/ADR-035-snapshot-attribution|ADR-035]]
- **GitHub**: [#363](https://github.com/chatondearu/fluffmind/issues/363) (snap-1 #364, snap-2 #365, snap-3 #366)
- **Date**: 2026-12-16
- **Board**: [[../board/epic-git-attribution|epic-git-attribution]]

## Summary

Snapshots stop being one `fluffmind snapshot` commit of everyone's changes after 2 minutes. The
server records who wrote each path and through which path (web, agent, device); once an author
has been idle 5 minutes (or pauses 30 s after an hour of writing), it commits that author's
paths alone, authored by their chosen or pseudonymous identity, with a generated message and
trailers. The sidebar shows "Modified, not synced" from the first write and syncs on click.

## Constraints (from ADRs)

| ADR | Constraint |
| --- | ---------- |
| [[../decisions/ADR-021-rust-core-single-binary|ADR-021]] § 3–4 | No Git on the save path; snapshots optional, host `git`, never `git init` on their own; a rejected push keeps the commit (`diverged`). |
| [[../decisions/ADR-035-snapshot-attribution|ADR-035]] | Per-author groups, instance committer, generated messages, per-author idle, never the account email. |
| [[../decisions/ADR-034-agents-through-fluffmind-single-git-writer|ADR-034]] § 5 | The writer marker still gates every push; a claim commit stays `fluffmind: claim writer`. |
| [[../decisions/ADR-024-github-vault-deploy-keys|ADR-024]] | Every git call through `snapshot::git_command` (no global config, https/ssh only); § 4's rebase replaced by ADR-035 § 4a's replay. |
| [[../decisions/ADR-035-snapshot-attribution|ADR-035]] § 4a–4b | No conflict marker ever in the vault: in-memory replay, a conflict changes nothing; the checkout is journaled and recovered before any commit. |
| [[../decisions/ADR-026-vault-attachments|ADR-026]] § 7 | Tree caps (`tree_room`) and `EXCLUDE_TEMP` keep holding per commit. |
| [[../decisions/ADR-028-link-rewrite-on-move|ADR-028]] § 8 | A move and its link rewrites land in one commit (the mover's). |

## Scope

### In scope

- snap-1 (server): actor on every vault event, the attribution map, per-author commits, generated
  messages + trailers, per-author idle timers, shutdown flush, pseudonym identities, instance
  commits for unattributed paths, SSE `snapshot`.
- snap-2 (server + SPA): the profile commit identity (route + Settings → Account).
- snap-3 (SPA + one server guard): live status row, "Modified, not synced", click → sync now; 10 s
  gap on `POST /api/sync/snapshot`.

### Out of scope

- Verified GitHub identity (OAuth): backlog card [[../board/git-identity-github-oauth|git-identity-github-oauth]].
- Squash, history rewrite, signing; version history / restore / trash (topic B).

## Technical approach

### snap-1 — server

- `server.rs`: `VaultEvent` gains `actor: Option<Actor>` (`Actor { user: Option<i64>, via: Via }`,
  `Via::{Web, Agent(String), Device(String)}`); `send_quiet` passes it with the event's path(s) and
  change to `Snapshotter::touched(actor, change)`. Handlers already know the caller (`Member`,
  `SoloSession`, `AgentAuth`, device session); the emit helpers (`emit`, `emit_moved`,
  `emit_file_moved`, `emit_agent`) take the actor.
- Every emit names its paths. Today folder create and delete (`api.rs` `create_folder`,
  `delete_folder`) emit `tree` with no id: they pass the folder path, recorded as a folder entry
  (its pathspec covers every file under it, deletions included). A folder move records `from` and
  `to` the same way.
- Unattributed writes: `emit_from_sync` (sync-engine pulls) passes the actor `Instance`, which is
  an author like the others: its own 5-min timer (today these writes arm the 2-min debounce, so a
  pull into a quiet vault still gets committed). Files changed outside the app (watcher) arm
  nothing, as today: they are committed by the next run (G1 a).
- `snapshot.rs`: `State` gains `pending: BTreeMap<String, Touch>` (`Touch { author, others,
  via, kind, from, folder }`, keyed by vault path; a move records `from` → `to` and each rewritten
  note under the mover) and `authors: HashMap<AuthorKey, Activity>` (`last_write`,
  `active_since`). `touched` resets that author's 5-min timer; a timer that fires checks the
  author's `last_write` (same token pattern as today's `saves` counter); after `active_since` +
  1 h the timer is 30 s.
- Two run scopes, each caller named:
  - `Due` — an author's timer and the GitHub periodic check (`start_updates`): commit only the
    groups whose author is idle (timer elapsed); never a group of an author still writing (A5).
  - `All` — Snapshot now (`POST /api/sync/snapshot`, `/core/v1/…/snapshot`), Check now, Apply,
    and the claim's pending commit (`claim_with`): every group, then the unattributed rest. These
    are explicit user actions (A6: "sync now").
  - Shutdown (`server::Handle` drain: window close, Ctrl+C, agent-service handover) runs `All`'s
    commits **without network** (no fetch, rebase or push: a GitHub fetch may take 10 min); the
    status then says not synced and the next run pushes.
  - Vault open (`check_waiting`, not on a vault edit): uncommitted paths or unpushed commits left
    by an earlier process start a `Due` run at once (ADR-035 § 2). Every snapshot commit, the
    claim included, passes `--no-gpg-sign`.
- Each group, under the vault write lock: its paths are intersected with `git status --porcelain
  -z --untracked-files=all -- . EXCLUDE_TEMP` (`--untracked-files=all`: a new folder is listed
  file by file, never as one `x/` line, so each file still goes to its own entry; its paths are relative to the repository root: strip `git rev-parse
  --show-prefix` first, or a vault inside a project — `foam/` — would match nothing and every
  commit would turn into an instance commit; a note created then deleted, or an ignored path, is
  dropped, never an error). Each changed path belongs to the **most specific** pending entry
  naming it: its own file entry, else the deepest folder entry above it. So a folder entry takes
  only the status paths under it that no other entry names (Bob creates folder `x`, Alice writes
  `x/a.md`, Bob goes idle first: Bob's commit has `x`'s other changes, never `x/a.md`). A group
  left with no path is skipped (`git add -A --` / `git commit --` with no pathspec take
  everything). The rest is passed as literal pathspecs
  (`:(literal)<path>`, so `[`, `*`, `?` in a name never match another author's file): `git add
  -A -- <paths>` then `git commit -q --no-verify --author=<ident> -F - -- <paths>` (message on
  stdin; the pathspec on the commit too, as `commit_pending` does today with `.`, so nothing
  staged in an enclosing repository — PRD-052's `foam/` inside a project — is ever committed),
  `GIT_COMMITTER_NAME/EMAIL` set; then drop the group's entries. Then, in every run, the dirty
  paths no entry of `pending` names (nobody recorded them: edits outside the app, a crash; a path
  an active author holds is never among them) are one last commit authored by the instance,
  generated message, the same literal pathspecs (G1 a; `Fluffmind-Via` omitted).
- Fetch, bring in, push after the commits (PRD-053 R1 a, ADR-035 § 4a), in `snapshot.rs` `sync`:
  - Fetch on every run (it never touches the work tree). Count `behind` for every vault (a Git
    `sync` vault without GitHub rebases on every run today: `None => 1`).
  - `behind == 0`: push the new commits at once, other authors still writing or not.
  - `behind > 0` and a change pending (`pending` non-empty or a dirty path): do nothing more;
    status `pending` ("not synced"); the run that commits the last group brings them in.
  - `behind > 0`, nothing pending: `replay(onto = origin/<branch>)`, replacing `git rebase`:
    for each `C` of `rev-list --reverse <upstream>..HEAD`, `git merge-tree --write-tree
    --merge-base=C^ <onto> C` (exit 1 = conflict → stop, `diverged`, nothing changed; a merge
    commit `C` → stop, `diverged`; a root commit `C` (no `C^`) → stop, `diverged` "unrelated
    histories"), `git commit-tree <tree> -p <onto> -F -` with `C`'s `GIT_AUTHOR_*` and the
    instance committer → `onto`; a tree equal to `onto^{tree}` is dropped (already upstream).
    Then `check_tree` on `onto` (GitHub caps), then the journaled checkout of ADR-035 § 4b under
    the write lock: nothing pending and `HEAD == <old>` re-checked (else stop, next run), journal
    `<git dir>/fluffmind-replay` (`<old> <onto>`, synced), `git read-tree -m -u <old> <onto>`,
    `git update-ref HEAD <onto> <old>`, journal removed; `on_change`. Then push.
  - `recover_replay` (ADR-035 § 4b step 4): on any failure of that checkout, and in
    `Snapshotter::new` / vault open before the first run and before the watcher starts. Roll
    forward when every `diff-tree <old> <onto>` path holds its `<old>` or `<onto>` content
    (`hash-object`) and `HEAD` is `<old>` or `<onto>`: per-path `update-index --index-info` /
    `--force-remove`, `checkout-index -f`, removals, `update-ref`, journal removed (a stale
    `index.lock` from our killed child removed first). Otherwise keep the journal, status `error`
    "An interrupted update needs attention: <paths>", and every commit of that vault (groups and
    G1's instance commit) refuses until it is resolved.
  - `git --version` < 2.40 (probed once per snapshotter): never replay; `behind > 0` → `diverged`
    "Update Git to 2.40 or later to bring remote changes in" (commits stay local).
  - `notify` mode: unchanged gate (`behind > 0 && !apply` waits); Apply runs the replay. The
    claim (`claim_with`, rebase on the writer's marker) uses the same replay.
- Status (`Status.status`): `pending` while `pending` holds any path, the tree has a change
  nobody recorded, or (snapshots that push) `HEAD` is ahead of `origin/<branch>` — commits not
  pushed, `notify` mode waiting for Apply included; `clean` only when none holds. The
  `saves` / `covered` counters go (one group's commit no longer covers everything).
- `snapshot/message.rs` (pure): `message(group) -> String`: subject from verbs + sorted paths
  (3 named, `and N more`, ≤ 72 chars, cut on a path boundary), body listing all when cut, then
  `Fluffmind-Vault:`, `Fluffmind-Via:` (one per distinct via, token / device names stripped of
  control characters), `Co-authored-by:` (sorted, deduplicated). Table-driven unit tests.
- Identities: migration adding table `git_identity (user_id INTEGER UNIQUE REFERENCES user(id) ON
  DELETE CASCADE, name TEXT, email TEXT, pseudonym TEXT NOT NULL, pseudonym_email TEXT NOT NULL)`
  (a `NULL` user = the solo owner, as `pref`); `identity(user) -> (name, email)`: the set fields;
  for the solo owner then the repository's `user.name` + `user.email` (`git config --local`, both
  set; G2 a); else the pseudonym, generated at first need: `Adjective Animal NNNN` from two
  built-in word lists and a random 4-digit number (G4 a), email
  `<adjective-animal-nnnn>@users.noreply.fluffmind.invalid` (G3 a). Resolved once per commit
  group, never cached across a profile change.
- Committer (and G1 author): `FluffMind (<host label>) <<instance id>@fluffmind.invalid>` (the
  instance id of table `instance`, the host label of the writer marker; G3 a), set through
  `GIT_COMMITTER_NAME/EMAIL`; the claim commit keeps its own message.
- After any snapshot run `AppState` emits `VaultEvent { change: "snapshot" }` → `/api/events`
  `reason: "snapshot"` (relayed by RS4 like any event).
- `fluffmind mcp` (stdio) and `/core/v1` writes: actor = the owner, via `agent stdio` /
  `web` (core bearer) — only where those processes run snapshots.

### snap-2 — profile identity

- `GET|PUT /api/account/git-identity` `{ name, email }` (`Need::Signed`; empty both = clear →
  pseudonym; email validated as `local@domain`, name ≤ 100 chars, no control characters, no
  `<>`); `GET` also answers the pseudonym in use. Route-table rows in `tests/solo_lock.rs` and
  `tests/team_mode.rs` (device 403, not relayed to a remote server: identities are per instance).
- SPA: Settings → Account section (`pages/settings/account.vue`, every signed-in session incl.
  the solo owner), name + email fields, help text on GitHub's noreply address, shows the
  pseudonym when empty. i18n EN + FR, DESIGN.md tokens; not in the prototype (app-only e2e).

### snap-3 — status and Sync now

- `api.rs` `snapshot_now`: a 10 s gap per vault → `429 { retryAfter }`; the palette and Settings
  "Snapshot now" show the wait too. `manual_slot` returns early without a remote today and its
  gap lives in `Remote::manual_gap`: the gap moves to the `Snapshotter` (from
  `Config::github_manual_gap`, renamed for every vault) and `Manual::Snapshot` is a third slot.
- Existing e2e: `e2e/parity/tree-move.spec.ts` (two `POST /api/sync/snapshot` a few seconds
  apart, each expecting `ok()`) retries after a 429's `retryAfter`; any other spec posting it
  twice likewise (grep `sync/snapshot` under `e2e/`).
- `useSnapshotStatus` refreshes `GET /api/sync-status` on the vault's events (`vaultEvent`
  listener, throttled to 1 per 2 s) and on `reason: "snapshot"`.
- `pending` reads "Modified, not synced" (`sync.snapshot.pending`, EN + FR): changes not committed,
  or commits not pushed (snap-1's status).
- The row (`VaultSidebar.vue`) also sums up sync targets ("1 conflict", read by
  `e2e/parity/sync.spec.ts`), shows when Git is off, and readers see it (403 on the write route):
  R2 a: the row is a sync-now button only while it shows Git's own state (`summary.label ===
  'git'`), Git snapshots are on, and the user can write the vault; otherwise it stays today's
  `NuxtLink` to `/settings/vault?tab=sync`. The `shell.footer` and `sync.spec.ts` parity tests
  updated and passing (app target).

## Tasks

- [ ] snap-1 [[../board/git-attribution-1-server|git-attribution-1-server]]
- [ ] snap-2 [[../board/git-attribution-2-profile-identity|git-attribution-2-profile-identity]] (after snap-1)
- [ ] snap-3 [[../board/git-attribution-3-status-sync-now|git-attribution-3-status-sync-now]] (after snap-1)
- [ ] ADR-035 → accepted, PRD-053 → shipped, AGENTS.md snapshot paragraph, user guide
      (`apps/docs/guide/`) Git section updated in the last card.

## Risks & mitigations

| Risk | Mitigation |
| ---- | ---------- |
| A write route forgets its actor → unattributed commit | Route tests assert the author of a commit per write route family. |
| Crash loses the map | Shutdown flushes; a crash's leftovers commit as the instance (G1 a). |
| Solo repo identity is someone else's (a shared clone) | Only read when the profile field is empty; the field overrides it. |
| Many authors → many commits and pushes | One push per snapshot run, after all groups. |
| Author string injection (`\n`, `<`) into `--author` / trailers | Sanitized at write (profile) and at use; arguments only, message on stdin. |
| Timers per author leak | One timer task per author at a time; entry dropped when its group commits. |
| Remote conflicts (GitHub `auto`) now meet several commits | The replay stops at the first conflicting one; `diverged`, nothing changed. |
| An interrupted checkout (disk full, crash, timeout kill) or a failed `update-ref` leaves a half state that G1 then commits | Journal + recovery before any commit (ADR-035 § 4b); test with a failing `update-ref` and a checkout killed half-way. |
| A folder entry commits another author's file under it mid-typing | Each path belongs to its most specific entry; test Bob's folder / Alice's file. |
| Status paths are repository-relative in a vault inside a project | Strip `--show-prefix`; the enclosing-repository test checks the commit author, not only the paths. |
| Rebase refused while other authors' files are modified | R1 a: bring remote commits in only when nothing is pending; push at once when the remote did not move. |
| A conflict leaves markers in a note (maintainer condition) | In-memory replay, work tree touched only by a clean `read-tree -m -u`; test asserts no `<<<<<<<` in any file and HEAD / files unchanged after a conflict. |
| Host `git` < 2.40 | No automatic replay, `diverged` with an "update Git" message; CI and the image run a recent `git`; documented in the user guide. |
| A user's staged files in an enclosing repository land in a FluffMind commit | Pathspec on every `git commit`; test with a staged file outside the vault. |
| A name with `[`, `*`, `?` globs over another author's file; a vanished path fails the group | `:(literal)` pathspecs, intersected with `git status` first. |
| A periodic check commits mid-typing | Only `Due` groups from timers and `start_updates`; `All` only from explicit actions. |
| Shutdown blocked by a slow fetch | Shutdown commits without network. |

## Test plan

- [ ] `snapshot/message.rs` table tests (verbs, move, cut at 3 / 72 chars, trailers, sanitizing).
- [ ] `tests/` snapshot integration: two users → two commits with their `--author` and the
      instance committer; shared path → `Co-authored-by`; agent token → owner + `agent <name>`;
      idle 5 min / 1 h + 30 s with test durations (`Config` overrides, as `DEFAULT_IDLE` today);
      Snapshot now commits all; the GitHub periodic check commits an idle author's group but not
      an active author's; shutdown commits without fetching; a file written outside the app →
      instance-authored commit; a sync-engine pull in a quiet vault gets committed; folder delete
      and folder move attributed to their author; a note created then deleted before the commit,
      an ignored path and a name with `[` / `*` (literal pathspec) do not fail or widen the group;
      a file staged in an enclosing repository stays out of every commit; two authors, one still
      writing, remote moved → nothing brought in, the idle author's commit not pushed, status
      pending; then the last commit brings it in and pushes; remote not moved → pushed at once;
      a conflicting remote commit → `diverged`, HEAD, index and every file byte-identical, no
      `<<<<<<<` anywhere, also with GitHub `auto`, `notify` + Apply and a claim; a fake
      `git --version` < 2.40 → `diverged` with the update message; a failing `update-ref` (ref
      lock held) and a checkout cut half-way → recovery rolls forward, no instance commit of the
      remote's files; a file edited meanwhile → `error`, journal kept, no commit; a root local
      commit → `diverged`; a commit already upstream dropped; Bob's folder `x` and Alice's
      `x/a.md` (Bob idle first) → Bob's commit without `x/a.md`; a vault inside a project repo →
      commits authored by their users (prefix stripped); an empty group → no commit; status `pending` while one of two groups waits, and while commits are not
      pushed (`sync`, `notify` before Apply); solo with a repo identity → that identity; pseudonym
      format and stability; account email never in `git log`.
- [ ] snap-3: 429 within 10 s (route test); `tree-move.spec.ts` passes with the gap.
- [ ] snap-2: route tests, Vitest for the form helpers, app-only e2e of Settings → Account.
- [ ] snap-3: Vitest for the label / tone / click rule (R2), `shell.footer` parity test (pending
      after a save, clean after a click), `sync.spec.ts` conflict row unchanged, a reader's row.

## Verification

- [ ] `mise exec -- cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`
- [ ] `pnpm lint`, `pnpm typecheck`, `pnpm test`, `pnpm run parity`, `pnpm run test:parity` (app)
- [ ] `cda-design-loop` on snap-2 and snap-3
- [ ] Update foam / ADR if a new decision was made
