# PRD-043 — Rust core: one binary for VPS and laptop

- **Status**: shipped 2026-12-08 (PLAN-043 R8 removed the Node server; direction and the 7 follow-up questions decided by the owner 2026-12-07, see "Decisions"; measurements under "Success metrics")
- **GitHub**: none yet (execution status: [[../foam/board/epic-rust-core|epic card]])
- **Date**: 2026-12-07
- **Tags**: #product #architecture #deployment #auth
- **ADR**: [[../foam/decisions/ADR-021-rust-core-single-binary|ADR-021]]
- **Plan**: [[../plans/PLAN-043-rust-core|PLAN-043]]

## Problem

FluffMind is hard to set up and run ([[../foam/architecture/refactor-direction-2026-12|audit]]):

- A hosted multi-user install takes about 20 steps, 3 to 4 containers, about 24 env vars, 5 hand-made secrets and 2 GitHub integrations.
- The laptop package needs Git installed and runs 2 processes (embedded Node + Rust daemon).
- Every save is a Git commit (git-live), or a draft under `writers/` that no UI publishes (mesh-live).

The owner wants one program that runs the same way on a VPS (centralise vaults, optionally for a team) and on a single laptop (no account at all).

## Goals

- [ ] **One native binary** (`fluffmind`) serves the UI, the vault API, the index and graph, MCP and the agent API, and auth. No Node, Postgres or Git is needed at runtime.
- [ ] **VPS in about 3 steps, 1 container, at most 1 secret**:
  1. Create a Coolify (or compose) resource on the image.
  2. Set `FLUFFMIND_ADMIN_PASSWORD` (or the forward-auth settings).
  3. Deploy, open the URL, add vaults.
- [ ] **Laptop in about 2 steps, 1 file**:
  1. Download the binary for your OS.
  2. Run `fluffmind serve --vault ~/notes` (opens the browser).
- [ ] **Solo mode needs no account.** The owner can optionally lock it with a master password or a PIN (PIN on loopback only).
- [ ] **Team mode on a FluffMind server**: users, teams, per-vault roles, invitations. Accounts and teams exist only on a server; without one, FluffMind is a local app with no accounts.
- [ ] **Forward-auth** from a reverse proxy (Coolify, Authelia, Tailscale), opt-in by config.
- [ ] **A save writes the file only.** Git is an optional per-vault snapshot, never a nested `git init`.
- [ ] **No lost data in migration** from v1: workspaces, vault configs, users and drafts are carried over by a tool with a dry run.

## Non-goals

- Live multi-device sync. The iroh mesh is frozen (owner D4) and comes back later as an optional module through its own PRD. Meanwhile: Git snapshots (`sync` mode) or an external file sync (Syncthing). Only the owner uses mesh-live today, so freezing it breaks no other user.
- OIDC or any third-party login (owner decision 4). Forward-auth (D3) covers SSO setups.
- A bundled Git. Snapshots use the host's `git` when present (owner decision 7).
- Same-note real-time collaboration, CRDT.
- GitHub integration of any kind: OAuth login, GitHub App, webhooks, collaborator sync, repo creation. A Git remote + credential (deploy key or credential helper) replaces it.
- Sending email. Invitations are links that the inviter copies.
- An instance-admin console beyond user, team and vault management (no repair tools: reset-hard, rebind orphan, session repair).
- A desktop shell (Electron/Tauri). The browser is the UI.
- New features on the Node server during the port: it is feature-frozen, bug and security fixes only (owner decision 1).

## Users & scenarios

| Persona | Scenario |
| ------- | -------- |
| Solo, laptop | Downloads one file, runs `fluffmind serve --vault ~/notes`, edits notes in the browser. No account. Optionally sets a PIN or a master password so other local users cannot open it. |
| Solo, VPS | Deploys one container with an admin password, adds three vaults (one cloned from a Git remote with `git = "sync"`), reaches them from any browser. |
| Team, VPS | The admin creates a team, invites three people by link, gives the team `write` on the "handbook" vault and `read` on "archive". |
| Team behind SSO | Coolify/Authelia/Tailscale authenticates people; FluffMind trusts the `Remote-User` header from the proxy and auto-creates users. |
| Agent | Claude Code reads and writes a vault through MCP (HTTP with a token, or `fluffmind mcp --vault …` over stdio), or through `packages/cli`. |
| v1 operator | Runs `fluffmind migrate-from-v1 --dry-run`, reads the report, applies it, switches the compose file to one service. |

## Requirements

### Deployment shapes

| | VPS | Laptop |
| --- | --- | --- |
| Artifact | One container image (static binary + CA certs + optional `git`) | One binary per OS (darwin-arm64, darwin-x64, linux-x64, win-x64) |
| Processes / ports | 1 / 1 | 1 / 1 (loopback) |
| Volumes | 1 data volume (config, SQLite, vaults by default) | Data dir in the OS app-data folder; vaults anywhere |
| Secrets | `FLUFFMIND_ADMIN_PASSWORD` once (bootstraps the first admin), or none behind forward-auth | none (optional PIN/password) |
| Git | optional, only for vaults with a snapshot mode (the image may include `git`) | the host's `git` if present; otherwise no snapshot (nothing bundled) |
| Setup target | about 3 steps | about 2 steps |

- [ ] The binary refuses a non-loopback bind in auth mode `none` (S0 guard kept, `FLUFFMIND_ALLOW_OPEN=1` override).
- [ ] Env vars in the VPS template: at most 6 (bind, data dir, admin password, auth mode, proxy header, proxy trusted addresses).

### Vaults (files first)

- [ ] `fluffmind.toml` in the data dir lists vaults: `id`, `name`, `path`, `content_roots`, `git` (`off` | `commit` | `sync`), optional `remote`. `--vault <path>` builds a one-vault config in memory.
- [ ] The admin UI adds, renames and removes vault entries (it never deletes folders).
- [ ] Save = atomic write + index update + SSE event. No Git call on the save path.
- [ ] Git snapshot: debounced (default 2 min idle), "Snapshot now" action, `diverged` status on a rejected push (local commit kept), no automatic `git init`; probe errors count as "inside a work tree" (fail closed). When no `git` is on `PATH`, a vault with a snapshot mode shows "snapshot unavailable" and saves still work.
- [ ] The URL scheme carries the vault id (`/v/<vault>/notes/<id>`), so links survive switching.

### Auth modes

| Mode | Who logs in | Where secrets live | Allowed bind |
| ---- | ----------- | ------------------ | ------------ |
| `none` | nobody (open) | — | loopback only |
| `pin` | the owner, with a 6+ digit PIN | argon2id hash in `fluffmind.toml` | loopback only |
| `password` | the owner, with a master password | argon2id hash in `fluffmind.toml` | any |
| `users` | team members | users + sessions in SQLite | any |
| `forward_auth` (add-on) | whoever the proxy vouches for | header name + trusted proxy addresses in config | any |

- [ ] `FLUFFMIND_ADMIN_PASSWORD` bootstraps a container with no shell access: on first start, in mode `password` it writes the master password hash; in mode `users` it creates the first admin. Later starts ignore it once a hash or an admin exists. On a laptop, `fluffmind set-password` / `set-pin` do the same.
- [ ] Session cookie: `HttpOnly`, `SameSite=Lax`, `Secure` when served over HTTPS; sessions in SQLite so logout and "revoke all" work.
- [ ] Failed logins are rate-limited per client and per account; a PIN locks after 5 failures for an increasing delay.
- [ ] Forward-auth trusts the header only from configured proxy addresses; from anywhere else the header is stripped.
- [ ] Every API route except `/health` and the login routes requires a session or a token (route-table test).

### Team model (minimum viable)

- [ ] **Users**: email, display name, argon2id password hash (nullable for forward-auth users), `admin` flag, disabled flag.
- [ ] **Teams**: a name and members. A user can be in several teams. Teams are the only grouping level: "orgs" in the owner's D2 map to teams (one instance = one organisation), so there is no org-within-instance layer.
- [ ] **Grants**: (vault, user or team, role). Roles: `read` (browse, search, MCP read), `write` (+ edit notes and folders), `owner` (+ manage the vault entry, its grants and its agent tokens). The highest grant wins.
- [ ] **Admins** manage users, teams and vault entries, and see every vault.
- [ ] **Invitations**: an admin or a vault owner creates a link (team and/or vault grant, expiry, single use). The invitee sets a name and password. No email is sent.
- [ ] **Agent tokens**: per vault, scoped `read` or `write`, hash-only (ADR-010/011 semantics).
- [ ] **Per-user preferences** (amendment, owner decision 2026-12-07, per-user pins from [[PRD-044-ui-redesign|PRD-044]] decision 4): a SQLite table keyed by user and vault, pinned notes first; solo modes use one implicit local user. Slice R5c ([[../foam/board/rust-core-user-prefs|card]]).

**Not carried over from Better Auth**: GitHub social login and GitHub-login invitations (`github_invitation`), the organization plugin's "active organization" in the session (replaced by the vault id in the URL), email invitation sending (it was a `console.log` placeholder), per-org custom access-control statements beyond `read`/`write`/`owner`, the public-signup policy (signup is by invitation only), and the instance-admin repair tools (ADR-013/014/015). No OIDC either (owner decision 4): accounts and teams are managed by the FluffMind server itself, and forward-auth covers SSO setups.

### Data model (no Postgres)

- **Config file** (`fluffmind.toml`): what an operator edits or reviews by hand: vaults, auth mode, solo secret hash, forward-auth settings, bind.
- **SQLite** (`fluffmind.db`, same data dir): `user`, `session`, `team`, `team_member`, `grant`, `invitation`, `agent_token`, `user_pref` (R5c amendment), `schema_version`. Created and migrated by the binary at start; WAL mode.
- **Files**: the vaults themselves; nothing else about notes is stored outside them. The index is in memory, rebuilt on start and kept fresh by a watcher.

Why SQLite and not files only: sessions and invitations change on every login and need expiry queries, and users, memberships and grants need uniqueness and referential integrity under concurrent requests. One embedded file gives that with no service, no secret and a one-file backup. Why not Postgres: it is the heaviest part of today's setup (a service, a secret, 9 migrations) for a few hundred rows.

### UI strategy

- [ ] Nuxt runs with `ssr: false`; `nuxi generate` output is embedded in the binary and served with an `index.html` fallback for client routes.
- [ ] SSR-only code is removed or made client-only:
  - `app/middleware/auth.global.ts` (server branch reads cookies with `useRequestHeaders`) and `app/composables/useAuth.ts` (Better Auth client, cookie forwarding) become a call to `GET /api/session`;
  - `useFetch`/`useAsyncData` calls in pages run on the client (no change in behavior beyond the first paint);
  - `/ws/vault` becomes an `EventSource` on the Rust SSE stream.
- [ ] Pages that disappear: `signup.vue` (invite-only), `accept-invitation/[id].vue` is rewritten for link invitations, `settings/admin*.vue` shrinks to users, teams and vaults, `WorkspaceGitHubSection.vue` is removed.
- [ ] Note HTML is rendered in the browser from the Markdown the API returns (today `GET /api/notes/:id` renders on the server with remark). The Rust API returns raw Markdown + parsed metadata + resolved links.
- [ ] Feature work on the UI continues during the port; it must target the API contract shared by both stacks.
- The visual and UX redesign of these screens is a sibling effort: [[PRD-044-ui-redesign|PRD-044]] ([[../foam/board/epic-ui-redesign|epic]]), starting after R4a.

### MCP and agent access

- [ ] MCP over streamable HTTP at `/api/mcp` with a bearer token, and over stdio with `fluffmind mcp --vault <path|id>` (shipped in the binary, which fixes "stdio needs a repo checkout").
- [ ] Same 7 tools as today: `get_workspace`, `search_notes`, `read_note`, `write_note`, `list_backlinks`, `get_graph`, `create_task` (tool names kept so existing agent configs keep working).
- [ ] The agent REST API used by `packages/cli` keeps its paths and payloads; the CLI test suite runs against the Rust binary.

### Migration from v1

- [ ] `fluffmind migrate-from-v1` with `--dry-run` (report only) and apply. It is idempotent and never deletes a file.
- [ ] Auth-off vault (`VAULT_PATH`) → vault entry `default`; its `.git`, if any, is used for snapshots.
- [ ] Workspaces (`WORKSPACES_ROOT/<orgId>` + `workspace_config`) → vault entries (id = org slug, path unchanged, content roots, Git mode from sync mode, remote from the GitHub link without credentials).
- [ ] Users → users (no password: each gets a set-password link in the report, or logs in through forward-auth); org members → one team per org with the same members, and a grant on that vault with the mapped role (`owner`/`write`/`read`).
- [ ] Mesh-live drafts under `writers/` → flattened into the canonical path; when both exist and differ, the draft is kept as `name.conflict-<writer>.md`. Each case is listed. Only the owner uses mesh-live (owner decision 6), so there is no path for other mesh users: no device or peer mapping, daemon state is ignored.
- [ ] Agent tokens → re-issued; the report lists which vaults had tokens.
- [ ] GitHub App / PAT links → dropped; the report lists vaults that need a Git credential for `sync` mode.

### Non-functional

- [ ] Cold start under 1 s on a 5 000-note vault on a laptop; save-to-SSE under 100 ms (measured, not guessed, in the slice that ports the index).
- [x] Container image under 40 MB; laptop binary under 30 MB (measured in R8: image 39.0 MB, darwin-arm64 binary 15.9 MB; see "Success metrics").
- [ ] No `unsafe` in the new crate; `cargo clippy -D warnings` and `cargo test` in CI.
- [ ] Parity gate per area before Node stops serving it: a shared fixture vault, the same requests to both stacks, the same JSON (minus known, listed differences).

## Related project memory

- ADRs: [[../foam/decisions/ADR-021-rust-core-single-binary|ADR-021]] (this direction), [[../foam/decisions/ADR-020-rust-daemon-iroh-transport|ADR-020]] (frozen mesh), [[../foam/decisions/ADR-010-mcp-workspace-tokens|ADR-010]], [[../foam/decisions/ADR-011-agent-tokens-and-cli|ADR-011]], [[../foam/decisions/ADR-012-workspace-content-roots|ADR-012]]
- Architecture: [[../foam/architecture/refactor-direction-2026-12|Refactor direction 2026-12]]
- Decision card: [[../foam/board/refactor-direction|refactor-direction]]
- Earlier PRDs replaced or frozen by this one: PRD-023, PRD-031, PRD-033, PRD-034, PRD-035, PRD-039, PRD-040, PRD-041 (replaced); PRD-042 (frozen with the mesh); PRD-032 (portable: superseded by the single binary)

## Decisions (owner, 2026-12-07)

These were the PRD's open questions; the owner answered all seven.

1. **Node feature freeze: yes.** No feature work on the Node server during the port, except bug and security fixes. UI work continues against the shared API contract.
2. **New crate.** The server is a new crate, `crates/fluffmind-server` (binary `fluffmind`). It reuses the daemon's modules (axum skeleton, Host/bearer/content-type guards, `fsio` atomic write) by copying them in; `crates/fluffmind-daemon` stays frozen and unchanged (D4), and iroh is not linked into the server.
3. **No kill criterion.** The port is not time-boxed; the strangler slices, parity gates and the Node freeze are the stall guards.
4. **No OIDC.** Team and account management go through the FluffMind server. Without a server, FluffMind is a local app only: no accounts, optional PIN or master password (D2). Forward-auth (D3) stays.
5. **No PIN on the LAN.** A PIN is loopback-only; a LAN or VPS bind needs a password (or `users` / forward-auth).
6. **Only the owner uses mesh-live.** Freezing it breaks nobody; the migration (R7) needs no path for other mesh users.
7. **Laptop Git: host only.** A Git snapshot uses the host's `git` if present; otherwise there is no snapshot. No Git is bundled.

## Open questions

None at the moment.

## Success metrics

- VPS setup measured at ≤ 3 steps, 1 container, ≤ 1 secret (from a blank Coolify).
- Laptop setup measured at ≤ 2 steps, 1 process, no prerequisite.
- `.env.example` has ≤ 6 variables.
- Zero files deleted or overwritten by the migration tool on the owner's real data (dry-run report matches the apply).
- The Node server and `packages/db` are gone from `main`.

### Measured in R8 (2026-12-08)

| Metric | Result |
| ------ | ------ |
| Container image (Alpine + `git` + static musl `fluffmind`, SPA embedded) | **39.0 MB** uncompressed (39 046 350 bytes, CI job `image`, PR #187) — under 40 MB, with little margin: `git` is most of the rest |
| Laptop binary, darwin-arm64 release | **15.9 MB** (15 854 192 bytes); archive `fluffmind-darwin-arm64.tar.gz` **6.0 MB**. Other targets: the `release-portable.yml` run |
| VPS setup | 3 steps, 1 container, 1 secret (generated by Coolify): README § VPS. Not yet run on a blank Coolify; CI job `image` runs the same flow with `docker compose` |
| Laptop setup | 2 steps (download + unpack, `fluffmind serve --vault`), 1 process, no prerequisite (`git` only for snapshots) |
| `.env.example` | 5 variables |
| Node server, `packages/db`, `packages/integrations` | deleted |

## Implementation pointer

[[../plans/PLAN-043-rust-core|PLAN-043]] — slices R0–R8, board cards under `foam/board/rust-core-*.md`.
