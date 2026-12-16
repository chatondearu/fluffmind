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
| [[../decisions/ADR-024-github-vault-deploy-keys|ADR-024]] | Every git call through `snapshot::git_command` (no global config, https/ssh only). |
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
  `emit_file_moved`, `emit_agent`) take the actor. `emit_from_sync` and the watcher pass none.
- `snapshot.rs`: `State` gains `pending: BTreeMap<String, Touch>` (`Touch { author, others,
  via, kind, from }`, keyed by vault path; a move records `from` → `to` and each rewritten note
  under the mover) and `authors: HashMap<AuthorKey, Activity>` (`last_write`, `active_since`).
  `touched` resets that author's 5-min timer; a timer that fires checks the author's
  `last_write` (same token pattern as today's `saves` counter); after `active_since` + 1 h the
  timer is 30 s. `run` (Snapshot now, shutdown) commits every group; a timer commits its author's
  group only. Each group: under the vault write lock, `git add -A -- <paths>` (with
  `EXCLUDE_TEMP`), `git commit --author=<ident> -F -` (message on stdin) with
  `GIT_COMMITTER_NAME/EMAIL` set; drop the group's entries after the commit; then one
  fetch/rebase/push as today. Then any dirty path left (`git status --porcelain`, nobody
  recorded it: edits outside the app, sync pulls, a crash) is one last commit authored by the
  instance identity, with a generated message (G1 a; `Fluffmind-Via` omitted).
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
- Shutdown: `server::Handle` drain calls `run()` on every snapshotter before closing vaults
  (desktop close flow, Ctrl+C, agent-service handover).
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

- `api.rs` `snapshot_now`: a 10 s gap per vault (reuse `manual_slot` with a new `Manual::Snapshot`
  slot, for every vault, not only GitHub ones) → `429 { retryAfter }`; the palette and Settings
  "Snapshot now" show the wait too.
- `useSnapshotStatus` refreshes `GET /api/sync-status` on the vault's events (`vaultEvent`
  listener, throttled to 1 per 2 s) and on `reason: "snapshot"`.
- `pending` reads "Modified, not synced" (`sync.snapshot.pending`, EN + FR); the row becomes a
  button that `POST`s `sync/snapshot` (busy state, 429 → wait shown, error toast as the
  palette's), keeping its tone dot; Settings stays reachable from the footer's Settings link and
  the palette. `shell.footer` parity test updated to the new behaviour (app target).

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
| Rebase conflicts (GitHub `auto`) now see several commits | Same rebase path; `diverged` unchanged. |

## Test plan

- [ ] `snapshot/message.rs` table tests (verbs, move, cut at 3 / 72 chars, trailers, sanitizing).
- [ ] `tests/` snapshot integration: two users → two commits with their `--author` and the
      instance committer; shared path → `Co-authored-by`; agent token → owner + `agent <name>`;
      idle 5 min / 1 h + 30 s with test durations (`Config` overrides, as `DEFAULT_IDLE` today);
      Snapshot now commits all; shutdown flush; a file written outside the app → instance-authored
      commit; solo with a repo identity → that identity; pseudonym format and stability; account
      email never in `git log`.
- [ ] snap-3: 429 within 10 s (route test).
- [ ] snap-2: route tests, Vitest for the form helpers, app-only e2e of Settings → Account.
- [ ] snap-3: Vitest for the label / tone, `shell.footer` parity test (pending after a save, clean
      after a click).

## Verification

- [ ] `mise exec -- cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`
- [ ] `pnpm lint`, `pnpm typecheck`, `pnpm test`, `pnpm run parity`, `pnpm run test:parity` (app)
- [ ] `cda-design-loop` on snap-2 and snap-3
- [ ] Update foam / ADR if a new decision was made
