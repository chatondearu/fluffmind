# PLAN-043 — Rust core: one binary for VPS and laptop

- **Status**: draft
- **PRD**: [[../prd/PRD-043-rust-core|PRD-043]]
- **GitHub**: none yet (execution status: [[../foam/board/epic-rust-core|epic card]] + one card per slice)
- **Date**: 2026-12-07

## Summary

Replace the Node server (Nuxt/Nitro + Better Auth + Postgres) and the sync daemon sidecar with one Rust binary, `fluffmind`. It serves the Nuxt UI as an embedded SPA, the vault API, the index and graph, MCP and the agent API, and auth (none / PIN / password for solo, users and teams for a VPS, forward-auth as an add-on). Vaults come from `fluffmind.toml`; a save writes the file only; Git is an optional snapshot. The port follows a **strangler** path: Rust first runs behind the existing Node server, then becomes the front door, then Node is deleted.

## Constraints (from ADRs)

| ADR | Constraint |
| --- | ---------- |
| [[../foam/decisions/ADR-021-rust-core-single-binary|ADR-021]] | One binary, config-file vaults, file-only saves, Git snapshot opt-in and never a nested `git init`, auth modes, SQLite (no Postgres), strangler, mesh frozen. |
| [[../foam/decisions/ADR-020-rust-daemon-iroh-transport|ADR-020]] | Frozen: do not change `crates/fluffmind-daemon`. If its CI job breaks on a bump, exclude it from the workspace instead of fixing it. |
| [[../foam/decisions/ADR-010-mcp-workspace-tokens|ADR-010]] / [[../foam/decisions/ADR-011-agent-tokens-and-cli|ADR-011]] | Tokens stay hash-only; MCP tool names and agent REST paths stay stable. |
| [[../foam/decisions/ADR-012-workspace-content-roots|ADR-012]] | Content roots keep their semantics; they move into the vault entry. |
| [[../foam/decisions/ADR-008-inline-rich-contenteditable|ADR-008]] | The editor stays contenteditable + markdown-as-you-type; no editor engine change during the port. |
| [[../foam/decisions/ADR-001-markdown-git-source-of-truth|ADR-001]] (amended) | Plain Markdown files stay the only note storage. |

Do not violate accepted ADRs without superseding them.

## Scope

### In scope

- New crate `crates/fluffmind-server` (binary `fluffmind`; owner decision 2): config, vault file API, index/links/graph/search, SSE, Git snapshot, auth modes, SQLite store, team model, MCP (`rmcp`) + agent REST, embedded SPA, `migrate-from-v1`.
- Nuxt switched to SPA mode; SSR-only code removed; note HTML rendered in the browser.
- Node-side safety follow-up from S0 (R0), because Node stays live for weeks.
- Packaging: one container image, one binary per OS; compose and Coolify files with one service.
- Deletion of the Node server, `packages/db`, `packages/integrations` (GitHub, mesh client, simple-git), the portable Node launchers.

### Out of scope

- Mesh sync (frozen, D4), CRDT, GitHub integrations, email, desktop shell.
- New editor, board or graph features on the server side during the port.
- Changing `crates/fluffmind-daemon`.

## Technical approach

### Strangler in three phases

```mermaid
flowchart LR
  subgraph P1["Phase 1 — R1…R3: Node front, Rust back"]
    B1[browser] --> N1["Nuxt/Nitro<br/>(Better Auth, SSR)"]
    N1 -->|"bearer FLUFFMIND_CORE_TOKEN<br/>+ vault id"| R1["fluffmind (Rust)<br/>files, index, graph, snapshot"]
  end
  subgraph P2["Phase 2 — R4…R7: Rust front"]
    B2[browser] --> R2["fluffmind (Rust)<br/>SPA + API + auth"]
    R2 -.->|"unported /api/* only,<br/>FLUFFMIND_LEGACY_URL"| N2["Nuxt/Nitro (legacy)"]
  end
  subgraph P3["Phase 3 — R8: Rust only"]
    B3[browser] --> R3["fluffmind"]
  end
  P1 --> P2 --> P3
```

- **Phase 1.** Node keeps the UI, SSR and Better Auth. When `FLUFFMIND_CORE_URL` is set, Node forwards vault reads and writes to Rust with a bearer token and the resolved vault id/path (the same pattern as today's `DaemonMeshTransport`). Unset = today's behavior.
- **Phase 2.** For solo instances (`none` / `pin` / `password`), Rust is the front door: it serves the SPA and every ported route, and proxies the rest to Node when `FLUFFMIND_LEGACY_URL` is set. Team instances switch at R5a, when team mode exists in Rust.
- **Phase 3.** Node is deleted once every route is ported and the migration tool has run on the owner's data.

### Parity gate

`scripts/parity/` holds a fixture vault and a runner that sends the same requests to Node and to Rust and diffs the JSON. A known difference is listed in a file next to the runner with a reason. An area moves to Rust only when its parity run is clean. The runner joins CI in R2a.

### Key files

- New: `crates/fluffmind-server/src/{main,config,vault,index,links,graph,search,events,snapshot,auth,store,mcp,agent,spa,migrate}.rs`
- Reused from the daemon by copying (the daemon stays frozen and unchanged, and iroh is not linked into the server): `crates/fluffmind-daemon/src/{server,fsio}.rs` (axum skeleton, Host/bearer/content-type guards, atomic write)
- Port from: `apps/web/server/vault/{parser,index,reader,wikilinks,folders,note-id,content-roots,mutations,write}.ts`, `apps/web/server/mcp/{server,handlers}.ts`, `apps/web/server/api/agent/**`
- UI: `apps/web/nuxt.config.ts`, `app/middleware/auth.global.ts`, `app/composables/{useAuth,useVaultInvalidate}.ts`, `app/pages/notes/[...slug].vue`
- Packaging: `Dockerfile`, `docker-compose.yml`, `docker-compose.coolify.yml`, `.env.example`, `.github/workflows/{ci,release-portable}.yml`

### Avoiding a months-long stall

1. **Every slice ships to `main`** behind a flag; the default behavior changes only when its parity gate is green.
2. **Solo first.** After R4b a laptop user runs one binary with no Node: about halfway through, not at the end.
3. **Node server feature freeze** (owner decision 1): bug and security fixes only. UI work continues against the shared API contract.
4. **One Rust slice in progress at a time.** R0 and UI work may run alongside it.
5. **No scope beyond parity** in a port slice. New behavior (auth modes, teams, snapshot) has its own slice.

### Sizes

S ≤ 1 day, M = 2–5 days, L = 1–2 weeks of focused, agent-assisted work. Total: 2 S + 8 M + 2 L, about **9 to 12 weeks**, plus R5c (S–M, added 2026-12-07). The port is not time-boxed (owner decision 3: no kill criterion).

## Tasks (slices)

Each slice has a board card `foam/board/rust-core-<id>-*.md` with the same acceptance.

### R0 — Node: no automatic nested `git init` (S0 follow-up) · S · no dependency

- `ensureWorkingCopy` no longer adopts a **non-empty** folder that is not a repository with an in-place `git init`, unless the operator opts in with `VAULT_GIT_INIT=1` (added to `.env.example` and both compose files). Empty or missing folders (new hosted workspaces, clones) keep today's behavior.
- `isInsideWorkTree` (`packages/integrations/src/git.ts`) fails closed: only the "not a git repository" answer means "outside"; any other error (missing binary, permissions, timeout) skips Git for that vault.
- Compose docs say that only `/vault` is mounted, so the container cannot see a parent `.git`.

Acceptance:
- [ ] Unit test: probe error other than "not a git repository" → no `git init`, the save still writes the file.
- [ ] Unit test: a non-empty plain folder without opt-in → no `.git` after a save; with `VAULT_GIT_INIT=1` → `.git` created.
- [ ] Unit test: an empty folder still gets `git init` (no regression for new workspaces).
- [ ] `docker compose up` with `VAULT_PATH=./foam` (inside this repo) leaves no `foam/.git` after an edit.

### R1 — Rust core skeleton + vault file API behind Node · M · no dependency

- New crate `crates/fluffmind-server`, binary `fluffmind serve` (owner decision 2). Config: `fluffmind.toml` + `--vault`. Reuses the daemon's modules by copying them in (axum skeleton, bearer / loopback Host / JSON content-type guards, `fsio` atomic write); `crates/fluffmind-daemon` is not edited and iroh is not a dependency. Refuses a non-loopback bind without a token.
- Routes: `GET|PUT|DELETE /core/v1/vaults/{vault}/notes/{id}`, `POST /core/v1/vaults/{vault}/folders`, `PATCH|DELETE …/folders/{path}` (create, rename, move, delete). Atomic write, per-vault in-process mutex. **No Git call** (audit S1, part 1).
- Node: when `FLUFFMIND_CORE_URL` is set, note and folder mutations go to Rust, then Node invalidates its index as today.

Acceptance:
- [ ] `cargo test`: write/read/delete/rename round-trip; concurrent writes to one note serialize; path traversal (`..`, absolute, symlink out of the vault) is rejected.
- [ ] With `FLUFFMIND_CORE_URL` set, editing a note in the existing UI changes the file and creates no Git commit.
- [ ] Without it, behavior is unchanged (existing test suite green).

### R2a — Parser, index, tree and read API in Rust + parity harness · M · blocked by R1

- Port frontmatter, title, tags, wikilink extraction, note ids, content roots, the in-memory index and a file watcher (`notify`).
- Routes: note list/tree, note read (raw Markdown + metadata + resolved links, no HTML).
- `scripts/parity/` runner + fixture vault; CI job runs it.

Acceptance:
- [ ] Parity clean on list, tree and read for the fixture vault (known differences listed).
- [ ] An external edit to a file shows up in the next read within 1 s.
- [ ] Cold start on a generated 5 000-note vault measured and written in the card.

### R2b — Links, backlinks, graph, search, SSE in Rust · M · blocked by R2a

- Backlinks, graph (nodes + edges as `GET /api/graph` returns them), keyword and frontmatter search, SSE `GET /core/v1/events` (note changed/created/deleted).
- Node proxies these reads when `FLUFFMIND_CORE_URL` is set.

Acceptance:
- [x] Parity clean on backlinks, graph and search.
- [x] A save emits one SSE event within 100 ms (test).
- [x] With the core enabled, the existing UI's graph, backlinks and search work unchanged (manual check written in the card).

### R3 — Git snapshot module in Rust (audit S1, part 2) · M · blocked by R1

- Per-vault `git = off | commit | sync`, debounce (default 2 min idle), `POST …/snapshot` ("Snapshot now"), status `clean | pending | diverged | error`.
- Shells out to the host `git` (ADR-003, amended) when it is on `PATH`; otherwise the vault reports `unavailable` and saves keep working. No Git is bundled (owner decision 7). Never runs `git init` unless the vault entry sets `git_init = true`; a probe error counts as "inside a work tree" (fail closed); a vault inside an enclosing repository commits only its own subtree.
- Node's git-live path is skipped for core-backed vaults; `SyncStatusBar` reads the Rust status.

Acceptance:
- [x] Integration test on a temp repo: N saves → one commit after the debounce.
- [x] Rejected push (bare remote advanced) → local commit kept, status `diverged`, no file overwritten.
- [x] Folder inside another repo without `git_init` → no nested `.git` (test).
- [x] `git = off` → no `git` process is spawned (test with a missing `git` binary on `PATH`).
- [x] `git = commit` with no `git` on `PATH` → status `unavailable`, saves succeed (test).

### R4a — SPA build + Rust front door for solo instances · L · blocked by R2b

- Nuxt `ssr: false`, `nuxi generate`; output embedded in the binary (`rust-embed` or `include_dir`), `index.html` fallback.
- Remove SSR-only code (`auth.global.ts` server branch, `useAuth` cookie forwarding); `/ws/vault` → `EventSource`; note HTML rendered in the browser.
- Rust serves `/api/*` routes the UI needs in solo mode natively; anything unported is proxied to `FLUFFMIND_LEGACY_URL` when set, else 404.
- Auth mode `none` only in this slice (loopback only, S0 guard semantics).

Acceptance:
- [ ] `fluffmind serve --vault <dir>` with no Node running: open, edit, create, rename, delete notes and folders; graph, backlinks, search and boards work.
- [ ] `fluffmind serve --host 0.0.0.0` in mode `none` exits with the S0 message unless `FLUFFMIND_ALLOW_OPEN=1`.
- [ ] `pnpm --filter @fluffmind/web run generate` builds; `pnpm typecheck` green.

### R4b — Solo lock (PIN / master password) + SQLite store · M · blocked by R4a

- Modes `pin` and `password`: argon2id hash in `fluffmind.toml` (`fluffmind set-password` / `set-pin` writes it; `FLUFFMIND_ADMIN_PASSWORD` sets the password on a container's first start), login page, session cookie, sessions in SQLite (`fluffmind.db`, created and migrated at start).
- Rate limit + PIN lockout. A PIN is loopback-only; a LAN or VPS bind needs a password (owner decision 5).

Acceptance:
- [ ] Route-table test: every route except `/health` and login returns 401 without a session.
- [ ] 5 wrong PINs → lockout with increasing delay (test).
- [ ] `pin` + non-loopback bind → refuses to start with a clear message.

### R5a — Team mode: users, teams, grants, invitations · L · blocked by R4b

- SQLite tables `user`, `team`, `team_member`, `grant`, `invitation`; mode `users`; first admin from `FLUFFMIND_ADMIN_PASSWORD`.
- Role check per route (`read`, `write`, `owner`, admin); vault list filtered by grants.
- Per-vault event filter: `GET /core/v1/events` sends a session only the events of the vaults it is granted (R2b streams every vault's events to any bearer).
- UI: users, teams and vault access in settings; invitation link create/accept; vault entries managed by admins (writes `fluffmind.toml` with `toml_edit`).
- Team instances can now switch to the Rust front door.

Acceptance:
- [ ] Role matrix test: each role × each route class gives the expected 2xx/403.
- [ ] Invitation link: single use, expires, grants the team/vault it names (test).
- [ ] A disabled user's sessions stop working at once (test).
- [ ] VPS dry run from a blank Coolify: ≤ 3 steps to a logged-in admin with two vaults (steps written in the card).

### R5b — Forward-auth header mode · S · blocked by R4b

- Config: header name, trusted proxy addresses (CIDRs), auto-create users on/off. Header stripped when the peer is not trusted.
- Works with `users` (maps to a user) and with the solo lock (maps to the owner).

Acceptance:
- [ ] Test: header from a trusted address → logged in; same header from another address → ignored (401).
- [ ] Test: auto-create off + unknown user → 403 with a clear message.

### R5c — Per-user preferences store (pinned notes) · S–M · blocked by R4b, R5a

Added 2026-12-07 (owner decision, PRD-044 decision 4: pinned notes are per user). Card: `foam/board/rust-core-user-prefs.md`; needed by UI-3.

- A table in the R4b SQLite store keyed by user and vault, pinned note ids first. Solo modes: one implicit local user; team mode: per account (R5a); forward-auth maps to the same user.
- Session routes to read and write the caller's own pins, on vaults they can read.

Acceptance:
- [ ] Two users pin different notes on one vault and each sees only their own (test).
- [ ] No grant on the vault → 403; no session → 401 (test).
- [ ] A renamed or deleted pinned note is updated or dropped (test).

### R6 — MCP + agent API in Rust · M · blocked by R2b, R4b

- `rmcp` streamable HTTP at `/api/mcp` and stdio via `fluffmind mcp --vault <path|id>`; the same 7 tool names and schemas.
- Agent REST paths used by `packages/cli`; tokens per vault, hash-only, `read`/`write` scope, in SQLite; token management UI.

Acceptance:
- [ ] MCP handler tests ported from `server/mcp/handlers.test.ts` pass against Rust.
- [ ] `packages/cli` test suite passes against the Rust binary.
- [ ] A `read` token cannot write (test); a token for vault A cannot read vault B (test).

### R7 — `fluffmind migrate-from-v1` · M · blocked by R5a, R6

- Reads Postgres once and `VAULT_PATH`/`WORKSPACES_ROOT`; writes vault entries, users, teams and grants; flattens `writers/` drafts; prints set-password links and the list of vaults that need a Git credential or re-issued tokens. As built: Postgres is read from a plain `pg_dump --data-only` file (`--dump`), not `DATABASE_URL`, so the binary links no Postgres client and the dry run and the apply read the same rows.
- `--dry-run` prints the full report; apply is idempotent and never deletes a file.
- No path for other mesh users: only the owner used mesh-live (owner decision 6), so draft flattening covers the owner's vaults and daemon state is ignored.

Acceptance:
- [ ] Fixture test (Postgres dump + workspace folders): dry-run report == apply result; a second apply changes nothing.
- [ ] Draft flatten: canonical missing → moved; both exist and differ → `.conflict-<writer>.md` kept; no file removed (test).
- [ ] Run on the owner's real data in dry-run; the report is reviewed by the owner before apply.

### R8 — Drop Node, one image, one binary · M (mostly deletion) · blocked by R3, R5a, R5b, R6, R7

- Delete `apps/web/server`, `packages/db`, `packages/integrations`, Better Auth, the `/__daemon` proxy, portable Node launchers; `apps/web` becomes the SPA only.
- `Dockerfile`: SPA build stage → Rust build stage → small runtime image (`runner` stays the last stage). Compose and Coolify files: one service, one volume. `release-portable.yml` → one binary per OS.
- `.env.example` ≤ 6 variables; README, `apps/docs`, AGENTS.md, `foam/architecture/monorepo.md` match the tree; superseded ADRs stay marked; PRD-043 → shipped.
- `crates/fluffmind-daemon` stays (frozen, D4).

Acceptance:
- [ ] `pnpm lint typecheck test build` and `cargo fmt/clippy/test` green.
- [ ] `docker compose up` starts one service; a save, a snapshot and an MCP call work.
- [ ] Laptop binary on each OS: start → save → stop smoke in `release-portable.yml`.
- [ ] Image and binary sizes measured and written in PRD-043.

### R9 — Embedded Git library for snapshots · M–L · blocked by R8 (backlog)

Added 2026-12-07 (owner, "option D" of the PR #173 review). Card: `foam/board/rust-core-embedded-git.md`.

- Replace the host `git` CLI in `snapshot.rs` with `gix` or `git2` (or a Fluffmind-owned shadow repository as fallback): no external program spawned by a snapshot, no host Git needed. Amends PRD-043 decision 7.
- After R8, not in parallel: one Rust slice in progress at a time, R3's hardened CLI path is safe enough until then, and R8's image and binary sizes give the baseline to judge the library's cost against.

## Risks & mitigations

| Risk | Mitigation |
| ---- | ---------- |
| Rewrite stall: months with no user-visible gain | Strangler, solo-first (one binary after R4b), one Rust slice at a time, Node feature freeze. No time-box (owner decision 3). |
| Two stacks drift while both live | Node server feature freeze; parity runner in CI; shared fixture vault. |
| Parser/graph parity bugs (wikilinks, frontmatter edge cases) | Golden fixtures from the existing TS tests; listed known differences only. |
| Auth bugs in a hand-rolled auth layer | Small surface (argon2id, opaque session ids in SQLite, `SameSite` cookies), route-table test for "everything needs auth", role matrix test, `cda-review` security pass per auth slice. |
| Forward-auth spoofing | Header trusted only from configured CIDRs, stripped otherwise; test both. |
| Migration loses data | Dry run first, never delete, idempotent, owner reviews the real dry-run report. |
| GitHub-OAuth users locked out after migration | Set-password links in the report, or forward-auth. |
| Frozen daemon breaks CI on a toolchain bump | Move it to the workspace `exclude` list (ADR-021 §8), do not fix. |

## Test plan

- [ ] `cargo test` per slice (unit + integration on temp dirs and temp Git repos).
- [x] `scripts/parity/` in CI from R2a (job `parity`).
- [ ] Existing `pnpm test` stays green until R8 deletes the code it covers.
- [ ] Ported MCP handler tests and the `packages/cli` suite against Rust (R6).
- [ ] Portable smoke on each OS in R8.

## Verification

- [ ] Lint / test / build per project conventions
- [ ] Update foam / ADR if a new decision was made
