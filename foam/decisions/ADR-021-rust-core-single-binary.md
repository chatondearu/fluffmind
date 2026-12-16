# ADR-021 — Rust core: one native binary, files-first vaults, Git as optional snapshot

- **Status**: accepted (owner decision 2026-12-07, D1–D5 on [[../board/refactor-direction|refactor-direction]]; same convention as [[ADR-020-rust-daemon-iroh-transport|ADR-020]]) — § 4 amended 2026-12-16 by [[ADR-035-snapshot-attribution|ADR-035]] (one commit per author after that author's pause, generated messages; remote commits come in through a conflict-free in-memory replay instead of `pull --rebase`)
- **Date**: 2026-12-07
- **Tags**: #architecture #deployment #sync #auth
- **PRD / plan**: [[../prd/PRD-043-rust-core|PRD-043]], [[../plans/PLAN-043-rust-core|PLAN-043]]
- **Supersedes** (their v1 code was deleted in [[../plans/PLAN-043-rust-core|PLAN-043]] slice R8):
  [[ADR-004-vault-engine-colocated|ADR-004]] (vault engine moves to the Rust crate),
  [[ADR-006-better-auth-workspaces|ADR-006]] (Better Auth orgs and GitHub login),
  [[ADR-007-distributed-workspace-lock|ADR-007]] (PG advisory + file lock),
  [[ADR-009-github-app-installations|ADR-009]] (GitHub App),
  [[ADR-013-admin-dangerous-workspace-ops|ADR-013]], [[ADR-014-admin-github-panel|ADR-014]], [[ADR-015-instance-admin-workspace-authority|ADR-015]] (instance-admin console)
- **Amends**:
  [[ADR-001-markdown-git-source-of-truth|ADR-001]] (Markdown files are the source of truth; Git is optional history),
  [[ADR-002-server-side-git-sync|ADR-002]] (Git leaves the save path and becomes an optional per-vault snapshot),
  [[ADR-003-simple-git-binary|ADR-003]] (the Rust core shells out to the host `git` binary, only for snapshots, only when enabled),
  [[ADR-010-mcp-workspace-tokens|ADR-010]], [[ADR-011-agent-tokens-and-cli|ADR-011]] (same hash-only tokens and surfaces, served by Rust, stored in SQLite),
  [[ADR-012-workspace-content-roots|ADR-012]] (content roots move into the vault entry of the config file)
- **Freezes** (owner D4: kept in the tree, not deleted, not developed): [[ADR-016-live-sync-transport|ADR-016]], [[ADR-017-path-ownership-layout|ADR-017]], [[ADR-018-sync-transition-dual-mode|ADR-018]], [[ADR-019-hosted-multi-browser-coherence|ADR-019]], [[ADR-020-rust-daemon-iroh-transport|ADR-020]]
- **Unaffected**: [[ADR-005-design-system-dual-entry|ADR-005]], [[ADR-008-inline-rich-contenteditable|ADR-008]]

## Context

The audit [[../architecture/refactor-direction-2026-12|Refactor direction 2026-12]] measured the setup cost of FluffMind today:

- A hosted multi-user install takes about 20 steps, 3 to 4 containers, 5 hand-made secrets and 2 GitHub integrations.
- The portable package runs 2 processes (embedded Node + Rust daemon) and needs Git installed.
- Two live write paths (git-live, mesh-live) run side by side, with 3 lock mechanisms.
- About two thirds of the server code serves multi-tenancy, GitHub and sync.

The audit recommended option A (lean Node core). The owner chose **option B, in full** (D1 = B), with these constraints:

- **D2 = 3 + solo.** Team management must exist on a VPS (users, teams, invitations). A solo mode must exist too. In solo mode no account is required, and the user may protect access with a master password or a PIN.
- **D3 = 3.** Both mechanisms, each opt-in by config: an owner/user secret with a session cookie, and a trusted forward-auth header from a reverse proxy.
- **D4 = 2.** The Rust daemon and iroh stay in the tree, frozen. Mesh sync is a later optional module.
- **D5 = 1.** S0 safety fixes shipped first (#162).

The owner then answered the PRD's seven follow-up questions the same day (recorded in [[../prd/PRD-043-rust-core|PRD-043]] § Decisions). In short: Node feature freeze, a new server crate, no kill criterion, no OIDC, PIN on loopback only, only the owner used mesh-live, and Git from the host only.

## Decision

1. **One native binary, `fluffmind`, for both shapes.** It is a Rust (tokio + axum) program. It serves:
   - the UI, built by Nuxt in SPA mode (`nuxi generate`) and embedded in the binary;
   - the vault API (notes, folders, tree, index, links, graph, search);
   - live updates over SSE (replaces `/ws/vault`);
   - MCP (`rmcp`, streamable HTTP + `fluffmind mcp` over stdio) and the agent REST API used by `packages/cli`;
   - auth.

   The VPS ships it as one small container image; the laptop ships it as one file per OS. No Node, Postgres or Git is needed at runtime.
2. **Vaults come from a config file.** `fluffmind.toml` lists vault entries: id, display name, folder path, content roots, Git snapshot mode, optional remote. It is the only vault registry. The admin UI edits it in place (`toml_edit`, comments kept). `--vault <path>` on the command line creates a one-vault config in memory.
3. **A save writes the file only**: atomic temp file + rename, then an index update and an SSE event. There is no Git call on the save path. A per-vault in-process mutex is the only lock.
4. **Git is an optional per-vault snapshot**: `off` (default), `commit`, or `sync` (commit, `pull --rebase`, push). It is debounced and has a "Snapshot now" action. A rejected push keeps the local commit and reports `diverged`; it never overwrites. Snapshots use the host's `git` if present; without it there is no snapshot and saves still work. No Git is bundled. The core never runs `git init` on its own: a folder that is not a repository root gets Git only through an explicit per-vault opt-in, and any error while probing the enclosing work tree counts as "inside a work tree" (fail closed).
5. **Auth modes are set in config, one per instance:**
   - `none`: no auth. Allowed only on a loopback bind (the S0 guard, kept: `FLUFFMIND_ALLOW_OPEN=1` is the only override).
   - `pin` / `password` (solo lock): one argon2id hash in the config, a session cookie, rate limiting and lockout on failures. A PIN is accepted only on a loopback bind; a non-loopback bind needs a password.
   - `users` (team mode): users with argon2id passwords, sessions, teams, per-vault roles (`read`, `write`, `owner`), an instance `admin` flag, and invitation links.
   - `forward_auth` (opt-in, combinable with `users` or the solo lock): trust a configured identity header (e.g. `Remote-User`) only from configured proxy addresses. In team mode it maps to a user, optionally auto-created; in solo mode it maps to the owner.

   Accounts and teams exist only on a FluffMind server. Without a server, FluffMind is a local app with no accounts (optional PIN or master password). There is no OIDC or other third-party login.
6. **Storage without Postgres.** The config file holds what an operator edits by hand (vaults, auth mode, solo secret hash, proxy settings). One SQLite file in the data directory holds what the app writes often or must keep consistent: sessions, users, teams, memberships, grants, invitations, agent tokens. The binary creates and migrates it on start; the operator never sets it up.
7. **Strangler migration.** The Rust core first runs behind the existing Nuxt server (Node authenticates, then forwards to Rust with a bearer token, as it does today with the daemon). It then becomes the front door and Node goes away. Feature work on the Node server is frozen during the port, except for bug and security fixes. The port is not time-boxed (no kill criterion). Slices and order: [[../plans/PLAN-043-rust-core|PLAN-043]].
8. **Mesh is frozen.** `crates/fluffmind-daemon` (iroh, signed entries, enrolment, relay) stays in the Cargo workspace and keeps its CI job while that job stays green with no work. If a toolchain or dependency bump breaks it, it moves to the workspace `exclude` list instead of being fixed. The new server lives in its own crate, `crates/fluffmind-server` (binary `fluffmind`). It reuses the daemon's modules (axum skeleton, guards, atomic write) by copying them in, so the frozen crate is not edited and iroh is not linked into the server. Only the owner used mesh-live, so freezing it breaks no other user. Mesh sync comes back only through a new PRD, as an optional module of the core.

## Alternatives considered

| Alternative | Why rejected |
| ----------- | ------------ |
| A — Lean Node core (the audit's recommendation) | Keeps Node in production and in the laptop archive. Team management (D2) would need Better Auth or a new Node auth layer anyway. The owner prefers one native binary for both shapes. |
| C — Prune in place (keep Nuxt + Better Auth + daemon, finish mesh-live) | Keeps two runtimes, Postgres, the relay and the draft/publish model. VPS setup stays around 8 steps. |
| Big-bang rewrite (stop v1, port everything, switch once) | A months-long stall with nothing shippable. The strangler keeps each slice usable. |
| Postgres for team mode | A service, a secret and backups for a few hundred rows. SQLite gives the same constraints in one file. |
| Everything in the config file (users, sessions too) | Sessions and invitations change on every login; a hand-edited file is the wrong place for them, and concurrent writes need a lock and a format. |
| Grow `crates/fluffmind-daemon` into the server, iroh behind a cargo feature | Touches the frozen crate now (D4). A new crate copies the few modules it needs. |
| OIDC / GitHub / Google login | Owner decision: accounts are managed by the FluffMind server; forward-auth covers SSO. |
| PIN on a LAN or VPS bind | A short PIN is guessable over a network even with lockout. LAN and VPS binds need a password. |
| Bundling Git in the laptop binary | Adds size and a second Git implementation for an opt-in feature; the host's `git` is used when present. |
| Server-side HTML rendering ported to Rust | A second Markdown renderer to keep in parity with the editor. Rendering moves to the browser, which already bundles the Markdown pipeline. |

## Consequences

- **Positive**:
  - VPS: about 3 steps, 1 container, 1 secret (or 0 behind forward-auth).
  - Laptop: about 2 steps, 1 file, no Git or Node prerequisite.
  - One server language. Writer-prefix rules stop being duplicated in TS and Rust once Node goes.
  - Editing a project's `foam/` folder becomes safe (no nested `git init`, no commit per save).
- **Negative**:
  - The port is L–XL. Two stacks run in parallel until parity, and the Node server is feature-frozen meanwhile.
  - GitHub login, the GitHub App, webhooks and collaborator sync are gone. Git access uses a deploy key or a credential helper.
  - Users who signed up with GitHub OAuth have no password: migration issues them a set-password link, or they log in through forward-auth.
  - Live multi-device sync (mesh-live) stops being a product feature until the mesh module returns. Existing `writers/` drafts must be flattened.
  - Agent and MCP tokens must be re-issued (hashes cannot be exported as secrets).
- **Constraint**:
  - The migration tool (`fluffmind migrate-from-v1`) must ship before Node is removed. It is idempotent, has a dry run, and never deletes a file.
  - Every ported area needs a parity gate (golden fixtures: the same vault through TS and Rust gives the same JSON) before Node stops serving it.

## References

- [[../architecture/refactor-direction-2026-12|Refactor direction 2026-12]] (audit, options A/B/C, baseline setup cost)
- [[../board/refactor-direction|Decision card]] (owner answers D1–D5)
- `crates/fluffmind-daemon/src/{server,fsio}.rs` (axum skeleton, Host/bearer guards, atomic write to start from)
- `apps/web/server/vault/`, `apps/web/server/mcp/`, `packages/db/src/{auth,permissions}.ts`, `packages/integrations/src/git.ts`
