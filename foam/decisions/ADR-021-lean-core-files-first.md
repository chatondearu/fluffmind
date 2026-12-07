# ADR-021 — Lean core: files first, one process, Git as optional snapshot

- **Status**: proposed (needs the owner's decision D1 on [[../board/refactor-direction|refactor-direction]]; void if option B or C is chosen)
- **Date**: 2026-12-07
- **Tags**: #architecture #deployment #sync #auth
- **Would supersede**: [[ADR-002-server-side-git-sync|ADR-002]], [[ADR-006-better-auth-workspaces|ADR-006]], [[ADR-007-distributed-workspace-lock|ADR-007]], [[ADR-009-github-app-installations|ADR-009]], [[ADR-013-admin-dangerous-workspace-ops|ADR-013]], [[ADR-014-admin-github-panel|ADR-014]], [[ADR-015-instance-admin-workspace-authority|ADR-015]]
- **Would park** (keep as history; revive only through a new PRD): [[ADR-016-live-sync-transport|ADR-016]], [[ADR-017-path-ownership-layout|ADR-017]], [[ADR-018-sync-transition-dual-mode|ADR-018]], [[ADR-019-hosted-multi-browser-coherence|ADR-019]], [[ADR-020-rust-daemon-iroh-transport|ADR-020]]
- **Amends**: [[ADR-010-mcp-workspace-tokens|ADR-010]], [[ADR-011-agent-tokens-and-cli|ADR-011]] (tokens are stored in config, not Postgres)

## Context

The audit [[../architecture/refactor-direction-2026-12|Refactor direction 2026-12]] measured what it costs to set up and run FluffMind today:

- A hosted multi-user install takes about 20 steps, 3 to 4 containers, 5 hand-made secrets and 2 GitHub integrations.
- The portable package runs 2 processes. By default its edits land in `writers/device/solo/` with no publish UI.
- Two live write paths (git-live, mesh-live) run side by side, with 3 lock mechanisms.
- About two thirds of the server code serves multi-tenancy, GitHub and sync. The core product (open, edit and browse Markdown with links and a graph) is about 1.2 k LOC.

The owner is a single user. The two shapes they need are a VPS that centralises their vaults and a standalone laptop.

## Decision

1. **One process, N vaults from config.** A `fluffmind.json` (or env) maps vault name → folder path (+ optional git remote, git mode, content roots). Postgres is not required. The same Nitro build ships as the Docker image and the portable archive.
2. **A save writes the file only** (atomic temp + rename, then index invalidate). No Git call on the save path. An in-process mutex is enough.
3. **Git is an optional per-vault snapshot**: `off` (default), `commit`, or `sync` (commit, `pull --rebase`, push). It is debounced and has a "Snapshot now" action. A rejected push leaves the local commit in place and shows "diverged". It never overwrites.
4. **Never `git init` a folder that is inside a Git work tree.** The snapshot uses the enclosing repository, or Git stays off.
5. **Auth = one owner secret** (session cookie) + hashed agent/MCP tokens in config. The server refuses a non-loopback bind without a secret. An optional trusted-proxy header mode is decided separately (D3).
6. **Parked**: the Rust daemon, iroh, the relay, `writers/` drafts and publish. The code stays in git history under tag `archive/mesh-2026-11`. Live multi-device sync returns only through a new PRD and only as an optional sidecar.
7. **Removed**: Better Auth orgs and invitations, the GitHub OAuth App and GitHub App, the webhook and collaborator cron, the instance-admin console, Postgres.

## Alternatives considered

| Alternative | Why rejected |
| ----------- | ------------ |
| B — Rust single binary (port the vault engine, MCP and auth to the daemon) | L–XL rewrite before the core UX gaps are closed. Same setup gain as A at many times the cost. |
| C — Keep the stack, finish mesh-live, retire git-live | Keeps two runtimes, the relay, enrolment and the draft/publish model. VPS setup stays at about 8 steps and 3–4 services. |
| Status quo (dual-mode) | The setup cost and the hazards stay, and every new feature must work across two live paths. |

## Consequences

- **Positive**: VPS setup in 3 steps (1 container, 1 secret). Laptop in 2 steps (Git optional). One runtime (Node). Large deletions (DB, GitHub, admin, mesh). Editing a project `foam/` folder becomes safe.
- **Negative**: no multi-human login on the VPS until a users slice is added. No live multi-device sync; Git snapshots or an external file sync replace it. Existing mesh-live drafts must be flattened, and agent tokens must be re-issued.
- **Constraint**: a migration tool (`migrate-from-v1`) must ship before the deletion slice. It must be idempotent and must never delete a file.

## References

- [[../architecture/refactor-direction-2026-12|Refactor direction 2026-12]] (audit, options, slices S0–S6)
- `packages/integrations/src/git.ts` (`ensureWorkingCopy`), `apps/web/server/vault/{write,lock}.ts`, `apps/web/server/utils/auth.ts`, `docker-compose.coolify.yml`, `scripts/portable/`
