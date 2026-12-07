# Agent instructions — Fluffmind

Read this before touching code. It covers repo-wide conventions and gotchas that were
expensive to discover once already — don't rediscover them. Package-specific detail
lives in nested `AGENTS.md` files (`apps/web/AGENTS.md`, `packages/design-system/AGENTS.md`)
— read the closest one to whatever you're editing, in addition to this one.

See `foam/product/design-rationale.md` for *why* the architecture looks like this. This
file is about *how* to work in the repo day to day.

## UI work and the design system

The root `DESIGN.md` is the **design system** (tokens, type, components, accessibility,
responsive rules); `cda-design-loop`, `cda-design-md` and `cda-design-audit` read it there.

- UI work must follow the root `DESIGN.md`.
- Use tokens (the `--fm-*` CSS variables from the tokens file in `packages/design-system`,
  or the Uno classes that wrap them), never raw colours or sizes. A missing value means
  a new token in `DESIGN.md` first.
- Every UI string goes through i18n (English default, French shipped); no hard-coded text.
- Run `cda-design-loop` before marking a UI card done.
- **UI redesign parity** (`foam/board/epic-ui-redesign.md`): the prototype in `prototypes/ui-redesign/`
  is the definition of done, checked by the Playwright suite in `e2e/parity/` (`pnpm run test:parity`,
  CI job `parity-ui`). A UI card ticks a checklist item only when it sets the item `done: true` in
  `e2e/parity/status.json` and the item's parity test (named by the id on the checklist line) passes on
  the `app` target in the same PR (a done item that cannot run on the app instance fails, it never
  skips). On mobile, primary controls go at the bottom (`DESIGN.md` § Responsive). **No silent deferral:** anything a UI card does not ship gets a new
  card linked from the epic's § Deferred work in the same PR, otherwise review blocks. Owner checkpoints
  (demo + OK) after UI-3 and after UI-6 gate the next cards.

## What this is

Fluffmind is a self-hostable, git-backed PKM app (an open-source alternative to
Obsidian). Full design rationale: `foam/product/design-rationale.md`. Roadmap:
[milestones](https://github.com/chatondearu/fluffmind/milestones) (P0 → P7). Execution
status: `foam/board/` (one card per item, source of truth). GitHub issues stay the
inbound/discussion surface.

**Direction (ADR-021, 2026-12-07):** the Node server, Postgres and the daemon sidecar are
being replaced by one Rust binary (`prd/PRD-043-rust-core.md`, `plans/PLAN-043-rust-core.md`,
epic `foam/board/epic-rust-core.md`). Until slice R8 lands, the layout below still
describes `main`. `crates/fluffmind-daemon` (mesh, iroh) is **frozen**: don't develop it.

## Monorepo layout

pnpm workspaces + Turborepo.

- `apps/web` — the Nuxt app. Everything runnable today lives here.
- `packages/design-system` — Reka UI + UnoCSS + Material Design 3 tokens. Has real
  content.
- `crates/fluffmind-daemon` — the sync daemon in **Rust** (ADR-020): HTTP
  `GET /health`, `PUT|GET /v1/notes`, plus the mesh surface (`PUT /v1/vaults/:id`,
  `POST /v1/mesh/changed`, `GET /v1/events` SSE, ticket/enrol routes) over an **iroh** peer
  (`src/mesh/`: signed entries, enrolment, notify-then-pull sync, relay). No Git. A Cargo workspace at the repo root,
  deliberately **outside** pnpm/Turborepo (`pnpm lint|test` do not cover it; CI has a
  separate `rust` job). Writer-prefix rules live in both TS (`apps/web/server/vault/`) and
  Rust and are pinned by one shared case table — change a rule in both.
- `crates/fluffmind-server` — the Rust core of ADR-021 (binary `fluffmind`). Since R1:
  `fluffmind serve` reads vaults from `<data dir>/fluffmind.toml` (`--data-dir` /
  `FLUFFMIND_DATA_DIR`, default `~/.fluffmind`) or `--vault <path>` (vault `default`), and
  serves note/folder writes under `/core/v1/vaults/{vault}/…` with no Git call. Guards and
  atomic write are **copies** of the daemon's (the daemon stays frozen); no iroh here.
  `FLUFFMIND_CORE_TOKEN` is required off-loopback. Nuxt forwards mutations to it when
  `FLUFFMIND_CORE_URL` is set (`apps/web/server/vault/core.ts`). Since R2a it also indexes
  (`parser.rs`, `index.rs`: gray-matter/js-yaml 3 frontmatter rules, first-heading title,
  wikilinks, `content_roots`, a `notify` watcher) and serves list + read. Since R2b it
  serves backlinks (on read), `…/graph`, `…/search` and an SSE stream `GET /core/v1/events`
  (one event per change made through its API); with `FLUFFMIND_CORE_URL`, Nuxt reads the
  graph, backlinks and MCP/agent search from it. Since R3 a vault entry may set
  `git = "commit" | "sync"` (and `git_init = true`; `--git` with `--vault`): a debounced
  snapshot (`snapshot.rs`, `GET|POST …/snapshot`) shells out to the host `git` if on
  `PATH`, never `git init`s by itself, and fails closed on a probe error. Since R4a it is
  the front door of a solo instance: the Nuxt SPA (`ssr: false`, `nuxi generate` output
  embedded by `rust-embed` from `apps/web/.output/public`; debug builds read the folder)
  and the UI's `/api/*` (`api.rs`, Node's shapes, first configured vault, SSE
  `/api/events` instead of `/ws/vault`); unported `/api/*` goes to `FLUFFMIND_LEGACY_URL`,
  else 404. Auth mode `none` only: no `FLUFFMIND_CORE_TOKEN` + non-loopback `--host` exits
  with the S0 message unless `FLUFFMIND_ALLOW_OPEN=1`; every write must be JSON (CSRF
  guard), so UI calls without a body send `body: {}`. Since R4b (`auth.rs`) a solo instance
  can be locked: `fluffmind set-pin` (6+ digits, loopback bind only) or `set-password` (8+
  characters; `FLUFFMIND_ADMIN_PASSWORD` sets it on a first start without a lock) write an
  argon2id hash to `[auth]` in `fluffmind.toml` and end every session. Sessions live in
  `<data dir>/fluffmind.db` (SQLite, `schema_version` migrations at start, token stored as
  SHA-256); cookie `fm_session` is `HttpOnly; SameSite=Strict`, plus `Secure` off loopback
  (so serve a LAN/VPS bind over HTTPS). Every route except `/health` and `/login` needs a
  session or the bearer token; a page request gets the binary's own lock page (401), never
  the SPA. 5 failed logins lock out for 30 s, doubling to 1 h (PIN: one shared counter;
  password: per client address, IPv6 by /64); 20 failures a minute from all clients pause
  every login. Each login re-reads the hash (a new secret of the same kind applies at once).
  The data dir is 0700, `fluffmind.toml` and `fluffmind.db*` 0600 (tightened on start).
  A `pin` lock with a non-loopback `--host` refuses to start.
  `tests/solo_lock.rs` holds the route-table test: list every new route there. Since R5a
  (`team.rs`) `[auth] mode = "users"` is team mode: users, teams, per-vault grants
  (`read`/`write`/`owner`, highest wins; admins own every vault) and single-use invitation
  links (`/invite/<token>`, no email) in `fluffmind.db`. A first start with
  `FLUFFMIND_ADMIN_EMAIL` + `FLUFFMIND_ADMIN_PASSWORD` switches to it and creates the first
  admin; it may start with no vault. The gate gives every route a class (`server.rs::need`:
  vault read/write/owner, admin, any account) and answers 403 below it; a new route needs a
  class there and a row in `tests/team_mode.rs`. Admins edit `[[vaults]]` from
  `/api/admin/vaults` (`toml_edit`, comments kept, vaults open and close without a restart;
  entry fields stay admin-only). Vault roots pass `config::check_roots` at start and on
  every edit: not `/`, the home folder or its parents, the data dir (or inside / above it), a
  system folder, or a parent/child of another vault. Event streams send a member only the vaults they can read
  and end with their session. Team logins are limited per account and per client; the
  global ceiling is 300 failures a minute (the solo 20 stays). Since R5b (`forward.rs`) a
  `[forward_auth]` table (`header`, `trusted_proxies` as exact IPs/CIDRs, never `/0`,
  `auto_create`) lets an SSO proxy sign people in, with a lock or `users` only (an open instance
  refuses it). The gate strips the header from every request and believes it only from a
  trusted TCP peer: team mode matches it to an account email (unknown → 403 unless
  `auto_create`, disabled → 403), a solo lock opens as the owner. A trusted proxy also names
  the client for the login limiter (`X-Forwarded-For` read from the right, never from an
  untrusted peer). Since R5c (`prefs.rs`) each user keeps per-vault preferences (pinned
  notes only) in table `pref` of `fluffmind.db` (a `NULL` user is the solo owner; an open
  instance opens `fluffmind.db` too): `GET|PUT /api/vaults/{vault}/prefs/pins`
  (`{ "pins": [...] }`), the read role is enough. A rename or delete through the API calls
  `AppState::pins_moved`; reads and writes drop ids that name no note. Since R6 (`agent.rs`,
  `mcp.rs`) agents use the binary: MCP at `/api/mcp` (`rmcp`, stateless) and over stdio
  (`fluffmind mcp --vault <path|id>`, write scope, no token), and the agent REST API of
  `packages/cli` (`/api/agent/*`), the 7 Node tools with the same names and schemas. Both take
  an agent token only (`fm_agent_…`, never a session: `server::Need::Agent`), stored as
  SHA-256 in table `agent_token`, per vault, `read`/`write`; a vault owner turns agent access on
  and manages tokens at `/api/vaults/{vault}/agent[/tokens[/{id}]]` (no screen until UI-9) or
  with `fluffmind token create|list|revoke` on the machine. Team mode caps a token at its
  issuer's role on each request. Every tool goes through the vault guards; answers over 1 MiB
  are refused (MCP tool error, REST 422). `packages/cli/src/core.test.ts` runs the
  CLI against `target/debug/fluffmind` (skipped without it, required in CI job `parity`).
  Since R7 (`migrate.rs`) `fluffmind migrate-from-v1` moves a v1 install in once: it reads a
  plain `pg_dump` (COPY format, no Postgres client in the binary) and `VAULT_PATH` /
  `WORKSPACES_ROOT`, writes vault entries (id = org slug, absolute paths, remote without
  credentials), accounts with no password, one team per org and per-user grants, and flattens
  `writers/` drafts (never deletes; a differing canonical keeps the draft as
  `name.conflict-<kind>-<id>.md`). `plan` (`--dry-run`) and `apply` share one plan, so the
  report is what apply does and a second apply changes nothing; each new active account gets
  a single-use set-password link (`/password/{token}`, table `password_link`; a lost one:
  `fluffmind password-link --user <email>`). Draft moves never land on an existing path (a
  dangling link included), through a symlinked folder, or under `.git`; only the six v1
  `public.*` tables of the dump are read.
  **A parser or index change on either side
  must keep `pnpm parity` clean** (`scripts/parity/`, CI job `parity`): add a fixture note
  for the case, or list a known difference with its reason.
- `packages/editor-blocks`, `packages/db` — still empty shells on purpose (P0
  scaffolding to lock in the monorepo shape; `src/index.ts` says which phase fills
  each in — P3, P2). Don't add content there until that phase's plan says so.
- `packages/integrations` — has real content since P1: Git plumbing
  (`ensureWorkingCopy`/`commitAndPush`, backing `writeToWorkspace`) via `simple-git`.
  GitHub OAuth/API and the MCP SDK wrapper are still unimplemented (P2/P5). Its `mesh/`
  folder holds `InMemoryMeshHub` (tests) and `DaemonMeshTransport` (HTTP client of the Rust
  daemon — Nuxt never links iroh; the former TCP hub and `MESH_TCP_*` are gone).

There is deliberately **no separate `vault-engine` package**: that logic lives in
`apps/web/server/vault/` because it currently has exactly one consumer. Don't extract
it preemptively; do extract it the day a second consumer (e.g. a standalone MCP
process) actually needs it.

## Toolchain

Prefer **host / Mise** (`mise.toml` pins Node 22 + pnpm) for day-to-day `node`/`pnpm`.
Fall back to `nix develop` (or `nix develop -c …`) when Mise binaries fail (e.g. NixOS
without nix-ld). Keep `.envrc` `use flake` as the hermetic shell; do not remove the flake.

## Commands

From the repo root (Turborepo fans these out to every package):

```sh
pnpm install
pnpm dev         # turbo run dev
pnpm build       # turbo run build
pnpm lint        # turbo run lint
pnpm typecheck   # turbo run typecheck
```

Or scoped to one package: `pnpm --filter @fluffmind/web run dev`.

The Rust daemon (Rust pinned in `mise.toml` / flake; iroh pinned to an exact version in
`crates/fluffmind-daemon/Cargo.toml` — bump monthly / on RUSTSEC, same as the relay):
`mise exec -- cargo fmt --check`,
`mise exec -- cargo clippy --all-targets -- -D warnings`, `mise exec -- cargo test`,
`mise exec -- cargo run -p fluffmind-daemon -- --self-check`.
The core: `mise exec -- cargo run -p fluffmind-server -- serve --vault "$VAULT_PATH"`, then
run Nuxt with `FLUFFMIND_CORE_URL=http://127.0.0.1:8788`. Solo without Node (R4a):
`pnpm --filter @fluffmind/web run generate`, then the same `serve` and open
`http://127.0.0.1:8788`. Lock it (R4b): `mise exec -- cargo run -p fluffmind-server -- set-pin`
(or `set-password`; `--data-dir` as for `serve`), then restart `serve`. Team mode (R5a): a
first `serve` with `FLUFFMIND_ADMIN_EMAIL` and `FLUFFMIND_ADMIN_PASSWORD` set and a blank
data dir, sign in at `/login`, add vaults with `PUT /api/admin/vaults/<id>` `{ "path": … }`
(a folder outside the data dir). Agents (R6): `mise exec -- cargo run -p fluffmind-server --
token create --vault default --scope write` (team mode: `--user <owner email>`; `token list`,
`token revoke <id>`), then point MCP at `http://127.0.0.1:8788/api/mcp` with
`Authorization: Bearer fm_agent_…` (or `FLUFFMIND_URL`/`FLUFFMIND_TOKEN` for the CLI); local
stdio: `mise exec -- cargo run -p fluffmind-server -- mcp --vault "$VAULT_PATH"`. From v1
(R7): `pg_dump --data-only` the v1 database to a file, then `mise exec -- cargo run -p
fluffmind-server -- migrate-from-v1 --dump v1.sql --dry-run` (with `VAULT_PATH` /
`WORKSPACES_ROOT` set as in v1, `--url` the new address), read the report, run it again
without `--dry-run`.

Or via Docker: `cp .env.example .env` (set `VAULT_PATH`), then `docker compose up` —
see the Dockerfile/compose files' own comments for what each stage/service is for.

`apps/web` needs a `VAULT_PATH` env var pointing at a folder of markdown notes to do
anything useful (there's no bundled sample vault — point it at any Foam/Obsidian-style
vault, including this repo's own future docs if you add one).

P2 env vars are now part of the standard environment shape:

- `AUTH_DISABLED` (optional, `true` in `.env.example`, `false` in the Coolify compose) —
  force P1 no-auth behavior. With auth off, the server exits at boot on a non-loopback
  host (`NITRO_HOST`/`HOST`/`NUXT_HOST`; unset counts as all interfaces outside `nuxi dev`)
  or a public URL (`SERVICE_FQDN_*`/`SERVICE_URL_*`, non-localhost `BETTER_AUTH_URL`)
  unless `FLUFFMIND_ALLOW_OPEN=1` (`server/plugins/00-open-instance-guard.ts`).
- `FLUFFMIND_ALLOW_OPEN` (optional) — `1` allows an auth-off server on a public bind/URL.
  The local `docker-compose.yml` sets it (port published on `127.0.0.1` only).
- `VAULT_READONLY` (optional) — when exactly `true`, reject vault mutations (HTTP 403).
- `VAULT_GIT_INIT` (optional) — `1` lets `ensureWorkingCopy` `git init` a **non-empty**
  vault folder that is not a repo; otherwise Git is skipped for it (empty folders are
  always init'd). Compose mounts only `/vault`, so it cannot see a parent `.git`.
- `FLUFFMIND_DAEMON_TOKEN` (optional) — daemon bearer token (`Authorization: Bearer`, every
  route except `/health`); **required** when the daemon binds a non-loopback `--host`.
  Without it the daemon only answers loopback `Host` headers (403, DNS rebinding); writes
  always need `Content-Type: application/json` (415; blocks no-cors `text/plain` posts).
- `SYNC_MODE` (optional, default `git-live`) — auth-off live path (`mesh-live` skips
  Git commit/push on note save; PRD-042). Auth-on uses `workspace_config.sync_mode`.
- `FLUFFMIND_DAEMON_URL` (optional, Nuxt side) — Rust daemon base URL; when set, mesh-live
  workspaces push their config (`PUT /v1/vaults/:id`) and bind a `DaemonMeshTransport`.
  `FLUFFMIND_DAEMON_TOKEN` is sent as the bearer (server-side only).
- Daemon-side mesh env: `FLUFFMIND_RELAY_URL` (self-hosted `iroh-relay`; n0 public relays are
  a dev fallback), `FLUFFMIND_MESH_DIRECT=1` (no relay: LAN / tests), `FLUFFMIND_MESH_MDNS=0`
  (disable LAN discovery), `FLUFFMIND_SYNC_INTERVAL_SECS` (fallback pull, default 60),
  `FLUFFMIND_DAEMON_DATA` (node key `node.key` 0600 + `vaults/*.json`, default
  `~/.fluffmind-daemon`).
- `WORKSPACES_ROOT` (optional, default `/data/workspaces`) — per-workspace vault root.
- `BETTER_AUTH_SECRET` / `BETTER_AUTH_URL` (required when auth is enabled).
- `GITHUB_CLIENT_ID` / `GITHUB_CLIENT_SECRET` (required for GitHub OAuth login).
- `GITHUB_SYNC_TOKEN_SECRET` (recommended when auth is on) — encrypts workspace PAT
  links at rest (falls back to `NUXT_SESSION_PASSWORD`, then a weak dev default).
- `GITHUB_APP_ID` / `GITHUB_APP_PRIVATE_KEY` / `GITHUB_APP_SLUG` / `GITHUB_APP_WEBHOOK_SECRET`
  (optional) — per-instance GitHub App for workspace repo linking via installation tokens;
  PAT linking remains fallback when unset. App permissions: Contents R/W, Metadata R,
  Administration R/W (create repos on workspace create), Members/collaborators R.
  Webhook secret falls back to `GITHUB_WEBHOOK_SECRET`. After adding Administration,
  operators must re-approve the App install on GitHub.
  Operator Coolify checklist: root `README.md` § Deploying (Coolify).
  Step-by-step GitHub App creation: root `README.md` § GitHub App setup (self-hosted).

## Cross-cutting gotchas

- **pnpm blocks native build scripts by default.** If a new dependency needs one,
  you'll hit `ERR_PNPM_IGNORED_BUILDS`. Approve it deliberately in
  `pnpm-workspace.yaml`'s `allowBuilds` — don't blanket-allow everything.
- **TypeScript import-extension convention differs by context, and this bit us
  twice:**
  - `packages/*` (except within `apps/web`) run standalone via raw
    `node --experimental-strip-types` for their own scripts (e.g.
    `design-system`'s `generate:css`), which needs the *exact* file extension in
    import specifiers. That's why `tsconfig.base.json` sets
    `allowImportingTsExtensions: true` and why these packages import siblings with
    explicit `.ts` (e.g. `./md3.ts`).
  - `apps/web` is bundled by Vite/Nuxt and uses **its own generated tsconfig**, not
    `tsconfig.base.json` — it does *not* have `allowImportingTsExtensions`. Imports
    there must be extensionless (`./parser`, not `./parser.ts`), or `nuxt typecheck`
    fails with `TS5097`.
  - When in doubt, match the sibling files in the same directory.
- **`turbo prune` doesn't carry shared root config referenced by relative path** from a
  package's own config (e.g. `packages/design-system/tsconfig.json` extends
  `../../tsconfig.base.json`). The Dockerfile copies it in explicitly after pruning —
  if you add another such shared root file, do the same there.
- Don't reach for a full rich-text/CRDT/ProseMirror-style editor engine for
  `editor-blocks` when that phase starts — the PRD deliberately scopes rich text down
  to contenteditable + markdown-as-you-type to contain that risk. Check
  `foam/product/design-rationale.md` § Editor and the P3 milestone before expanding scope.
- **`writeToWorkspace` (P1) shells out to a real `git` binary** via `simple-git` — the
  Alpine-based `dev` and `runner` Dockerfile stages install it explicitly
  (`apk add git`); a new stage that also runs writes needs the same. Every working
  copy also gets a repo-local `user.name`/`user.email` set programmatically (see
  `packages/integrations/src/git.ts`) — don't assume a global git config exists in
  whatever environment the server runs in.
- **Compose parity matters for P2 rollout.** Keep `.env.example`,
  `docker-compose.yml`, and `docker-compose.coolify.yml` aligned whenever auth or
  workspace-related env vars change (`AUTH_DISABLED`, `FLUFFMIND_ALLOW_OPEN`, `WORKSPACES_ROOT`,
  `BETTER_AUTH_*`, `GITHUB_CLIENT_*`, `GITHUB_SYNC_TOKEN_SECRET`, `GITHUB_APP_*`,
  `GITHUB_WEBHOOK_SECRET`, `VAULT_READONLY`, `VAULT_GIT_INIT`, `SYNC_MODE`, `SYNC_WRITER_DEVICE`,
  `FLUFFMIND_DAEMON_URL`/`_TOKEN`, `FLUFFMIND_RELAY_URL`, `FLUFFMIND_MESH_DIRECT`,
  `FLUFFMIND_SYNC_INTERVAL_SECS`). The `sync` (and optional `relay`) service must exist in
  both compose files.
- **Dockerfile: `runner` must stay the last stage.** A plain `docker build .` (Coolify's web
  service has no `target:`) builds the last stage. The `daemon-builder` / `daemon` / `relay`
  stages sit before it; add new targets there too. Keep the `relay` image tag equal to the
  `iroh` pin in `crates/fluffmind-daemon/Cargo.toml`.
- **Portable archives bundle the daemon** (`scripts/package-portable.mjs` → `bin/`), built
  natively per OS in `release-portable.yml`. Launcher changes need both `fluffmind.sh` and
  `fluffmind.cmd` (+ `fluffmind-daemon.ps1`). The launcher starts the daemon only with
  `--daemon` (S0: its saves fork into `writers/device/solo/` until a publish path exists);
  `node scripts/portable-smoke.mjs <package dir>` checks a default save into `smoke.md`, then
  start `--daemon` → daemon save → stop. The default run uses the package's own seeded
  `vault/` and checks the save is committed: the launchers set `VAULT_GIT_INIT=1` only for
  that default vault.

## Project memory

Structured memory under **`foam/`** at the repo root — read before product or
architecture decisions:

| Path | Purpose |
| ---- | ------- |
| `foam/index.md` | Map of Content (start here) |
| `foam/board/` | Kanban cards (execution status, source of truth) |
| `foam/decisions/` | Architecture Decision Records (ADRs) |
| `prd/` | Product Requirements Documents |
| `plans/` | Implementation plans |

**Protocol** (see `.cursor/rules/product-memory.mdc` and skill `foam-project-memory`):

1. Search `foam/decisions/` for related ADRs before changing architecture or
   cross-cutting behavior.
2. For non-trivial features, use or draft a PRD under `prd/`.
3. If the user requests something that **contradicts an accepted ADR**, cite the
   ADR and ask whether to supersede it (new ADR required).
4. After a new technical choice, add or update an ADR (template:
   `foam/decisions/ADR-template.md`).

**Kanban:** `foam/board/` is the execution source of truth (ai-dev-kit foam-first
kanban; format in `foam/board/README.md`) — change a card's `status` there, not on the
GitHub Project. GitHub issues stay the inbound/discussion surface (linked via
`github_issue` in card frontmatter).
