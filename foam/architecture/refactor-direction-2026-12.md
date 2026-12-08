# Refactor direction — simpler to set up and run (2026-12)

#architecture #deployment #sync

- **Status**: decided 2026-12-07 — the owner chose **option B (Rust core)**, not the option A recommended below ([[../board/refactor-direction|board card]], answers D1–D5)
- **Date**: 2026-12-07
- **Scope**: audit + options only. No code change in this document's PR.
- **ADR**: [[../decisions/ADR-021-rust-core-single-binary|ADR-021]] (accepted, option B). PRD: [[../../prd/PRD-043-rust-core|PRD-043]]. Plan: [[../../plans/PLAN-043-rust-core|PLAN-043]] (slices R0–R8 replace the S1–S6 slices of § 4, which assumed option A).

## TL;DR

1. FluffMind today runs **two live sync paths at once**: git-live (ADR-002) and mesh-live (ADR-016…020). Each path brings its own locks, services, secrets and admin tools.
2. **Hosted multi-user setup** today: 4 containers, about 24 env vars, 5 hand-made secrets and 2 GitHub integrations, in **about 20 steps**. **Laptop**: 3 steps. After those 3 steps, edits silently go to `writers/device/solo/…`, and **no UI publishes them back**.
3. Two hazards matter right now. Coolify's default (`AUTH_DISABLED=true` on a public domain) leaves the vault **open for read and write**. And pointing FluffMind at a project's `foam/` folder **`git init`s a nested repo** inside that project.
4. About two thirds of the server code serves multi-tenancy, GitHub and sync (orgs, GitHub App, admin, mesh). The editing, browsing and graph core is a small part of it (about 1.2 k LOC of vault read and write code).
5. **Recommendation: option A, "lean core".** One Node process serves N vault folders. A save writes the file and nothing else. Git becomes an optional, debounced snapshot. There is a single owner secret. Postgres, Better Auth orgs, the GitHub App, the admin panels and the mesh are parked.
6. Result: 1 image or 1 archive for both shapes. **VPS: 3 steps, 1 container, 1 secret. Laptop: 2 steps, Git optional.**
7. Before any refactor, ship **slice S0** (3 small safety fixes). It is worth doing under any option.
8. The Rust daemon and iroh are **frozen in the tree (D4)**: not deleted, not developed. Mesh sync returns later as an optional module, only when a real multi-device need shows up.
9. Owner decisions needed: [[../board/refactor-direction|board card]] D1–D5.

---

## 1. State of the codebase (evidence from code)

### 1.1 Monorepo map

How LOC were counted: `wc -l` on fish globs (`**/*.ts`, `*.vue`, `*.rs`, …), run in this worktree on 2026-12-07. Comments and blank lines are included. "tests" means files matching `*.test.ts` or `crates/*/tests/`. The numbers are approximate: use them for proportions, not as exact metrics.

| Path | Language / runtime | What it does | LOC (src / tests) |
| ---- | ------------------ | ------------ | ----------------- |
| `apps/web/app` | Vue 3 / Nuxt 4 (browser) | UI: sidebar, block editor host, graph, boards, settings, admin | ~8.7 k / — |
| `apps/web/server/vault` | TS / Nitro | Vault engine: parse, index, graph, write, lock, sync-mode, writers, publish, mesh apply | ~2.5 k / ~1.6 k |
| `apps/web/server/utils` | TS / Nitro | Auth helpers, **GitHub** (App, PAT, invitations, collaborator sync, webhook), **admin**, workspaces, agent tokens | ~3.3 k / ~3.6 k |
| `apps/web/server/api` + `routes` + `plugins` + `mcp` | TS / Nitro | **64 API routes** + `/api/mcp`, `/ws/vault`, `/__daemon` + 4 plugins + MCP server | ~3.2 k / ~0.4 k |
| `packages/editor-blocks` | TS + Vue | Block editor (contenteditable, markdown round-trip, slash commands) | ~2.4 k / ~1.0 k |
| `packages/integrations` | TS (Node) | `git.ts` (simple-git), `github/*` (GitHub REST), `mesh/*` (daemon HTTP client) | ~1.6 k / ~1.1 k |
| `packages/db` | TS (Drizzle + Better Auth) | 14 Postgres tables (auth, orgs, invitations, GitHub links, agent tokens, admin audit), 9 migrations | ~0.8 k / ~0.2 k |
| `packages/cli` | TS (Node) | `fluffmind` agent CLI over the agent REST API | ~0.3 k / ~0.5 k |
| `packages/kanban` | TS | Markdown board parser (P4) | ~0.2 k / ~0.03 k |
| `packages/design-system` | TS + Vue + UnoCSS | MD3 tokens + 12 components | ~0.6 k |
| `crates/fluffmind-daemon` | **Rust** (tokio, axum, iroh 1.4.1) | Notes HTTP API, signed-entry mesh, enrol tickets, relay client | ~3.2 k / ~1.4 k |
| `scripts/` + `scripts/portable/` | Node, sh, cmd, ps1 | Portable packaging + 3 launchers, migrations, smoke, board helpers | ~1.9 k |
| `Dockerfile`, 2 compose files, 3 workflows | Docker / GH Actions | 9 Docker stages (incl. web `runner`, `dev`, `daemon`, `relay`), CI (pnpm + Rust jobs), release-portable (4 OS) | ~0.7 k |
| `apps/docs` | VitePress (markdown) | User docs (getting started, self-hosting, GitHub App, MCP, agents) | docs only |

The cross-cutting share, from the files listed above:

| Concern | Main files | Approx. src LOC |
| ------- | ---------- | --------------- |
| **Core: read, render, graph** | `vault/{index,parser,reader,render,wikilinks,wikilink-render,service}.ts` | ~0.5 k |
| Core: write, folders, content roots | `vault/{write,mutations,folders,note-id,content-roots,atomic-write,readonly}.ts` | ~0.7 k |
| **Sync (both modes)** | `vault/{lock,sync,pull,sync-mode,writer-prefix,hosted-writer,mesh-*,publish,vault-invalidate,vault-ws-peers}.ts`, `integrations/mesh`, Rust crate | ~1.8 k TS + ~3.2 k Rust |
| **GitHub** | `utils/github-*.ts`, `integrations/github/*`, `api/github/**`, `api/workspaces/github/**`, webhook, `WorkspaceGitHubSection.vue` (815) | ~3.8 k |
| **Multi-tenant + admin** | `utils/{admin*,workspace-*,accept-*,repair-*,pin-*}.ts`, `api/admin/**` (15 routes), `settings/admin*.vue`, `WorkspaceMembersSection.vue`, `packages/db` | ~4 k |
| Agents | `mcp/*`, `api/agent/**`, `utils/agent-*`, `packages/cli` | ~1.0 k |

**Reading:** the product is "open, edit and browse Markdown with links and a graph". In TypeScript alone, that core (~1.2 k) is outweighed about **8 to 1** by GitHub, multi-tenancy and sync (~9.6 k). The Rust daemon comes on top of that.

### 1.2 Dependencies and their weight

| Dependency | Why it is there | Weight for a single owner |
| ---------- | --------------- | ------------------------- |
| `nuxt` 4 / Nitro / Vue / reka-ui / UnoCSS | UI + server | Core, keep |
| `remark`, `unified`, `gray-matter`, `d3-force`, `v-network-graph`, `chokidar` | Parse, graph, watch | Core, keep |
| `@modelcontextprotocol/sdk` | MCP for agents | Keep (agent memory use case) |
| `better-auth` + `drizzle-orm` + **Postgres 17** | Users, orgs, invitations | Heavy: a DB service and 9 migrations only for identity |
| `proper-lockfile` + PG advisory lock (ADR-007) | Cross-process write lock | Exists only because of per-save Git + multiple processes |
| `simple-git` + **host `git` binary** | Per-save commit/push | A runtime prerequisite on the laptop too |
| Rust toolchain 1.99.1, `iroh` 1.4.1, `iroh-relay` image | Mesh sync | Second language, second CI job, per-OS native builds, a relay to host |

### 1.3 Build, test, CI

- `pnpm lint | typecheck | test | build` through Turborepo. Cargo is separate: `fmt`, `clippy`, `test`, `--self-check`, and the contract smoke over a real socket.
- `release-portable.yml` builds 4 archives (darwin-arm64, darwin-x64, linux-x64, win-x64). Each one has an embedded Node runtime, the Nitro output and a natively built daemon.
- Three launchers must stay in sync (`fluffmind.sh` 378 LOC, `fluffmind.cmd` 259, `fluffmind-daemon.ps1` 55).

### 1.4 How each deployment shape is put together today

```mermaid
flowchart TB
  subgraph VPS["VPS / Coolify (docker-compose.coolify.yml)"]
    web["web: Nuxt + git binary<br/>:3000 public"]
    sync["sync: Rust daemon<br/>:8787 internal"]
    pg[("postgres 17<br/>:5432 internal")]
    relay["relay: iroh-relay<br/>:3340 public (profile)"]
    web -->|HTTP + bearer| sync
    web --> pg
    sync -.-> relay
    web --- v1[(vault-data)]
    web --- v2[(workspaces-data)]
    sync --- v1
    sync --- v2
    sync --- v3[(sync-data: node key)]
    pg --- v4[(postgres-data)]
  end
  GH["GitHub: OAuth App + GitHub App<br/>webhook + hourly collaborator cron"] <--> web
  subgraph Laptop["Laptop (portable archive)"]
    launcher["bin/fluffmind (sh / cmd)"] --> nuxt["embedded Node + Nitro<br/>:3000, AUTH_DISABLED"]
    launcher --> daemon["bin/fluffmind-daemon<br/>:8787"]
    nuxt -->|"/__daemon proxy (saves)"| daemon
    nuxt -->|"reads, folders, git-live"| vault[(vault folder<br/>git init'd)]
    daemon -->|"writers/device/solo/…"| vault
  end
  daemon -. "iroh (enrol by CLI ticket)" .- sync
```

### 1.5 Auth, workspaces, GitHub, MCP, agents

- **Auth on**: Better Auth with the organization plugin, where 1 org = 1 workspace = 1 folder under `WORKSPACES_ROOT`. Login is GitHub OAuth. Invitations and a public-signup flag exist. The instance admin has its own panels (ADR-013/014/015).
- **Auth off**: `requireWorkspacePermission` returns without any check (`server/utils/auth.ts:65`). Every route, including writes and `/api/mcp`, is then open to anyone who can reach the port.
- **GitHub**: 2 integrations (OAuth App for identity, GitHub App for repo access) plus an encrypted PAT fallback, a webhook, an hourly collaborator sync cron and repo creation on workspace create.
- **Agents**: MCP over HTTP (hashed workspace tokens) and over stdio (only from a repo checkout: `pnpm --filter @fluffmind/web mcp:stdio`), an agent REST API, and the CLI.

### 1.6 Dead, duplicated, half-done, over-engineered

| Kind | Item | Evidence |
| ---- | ---- | -------- |
| **Hazard** | Coolify "solo mode (fastest)" = `AUTH_DISABLED=true` on a generated public domain gives open read/write on the vault and MCP | `docker-compose.coolify.yml:28,43` (`SERVICE_FQDN_WEB_3000`, default `true`); `server/middleware/auth.ts:26`; `utils/auth.ts:65`; `routes/api/mcp.ts:11-22` (no bearer → write scope); README § Deploying |
| **Hazard** | `ensureWorkingCopy` runs `git init` whenever `<path>/.git` is missing, even when the folder sits **inside** a project repo (`<repo>/foam`): you get a nested repo, and every save commits into it | `packages/integrations/src/git.ts:24-26,146-149` |
| **Half-done** | Mesh-live drafts can never reach the canonical root from the UI: `POST /api/notes/publish` exists, but **no UI calls it** | `grep -rn publish apps/web/app` → no match |
| **Half-done, user-visible** | Portable default (daemon on): editing `projects/foo` writes `writers/device/solo/projects/foo.md` and moves the editor to that id. The original note never changes | `useNoteAutosave.ts:166-189`, `crates/fluffmind-daemon/src/writer.rs:117`, `scripts/portable/README.txt:35` |
| **Duplicated** | Two live write paths (git-live and mesh-live), switched per workspace | `vault/write.ts:105-171`, ADR-018 |
| **Duplicated** | Three lock mechanisms (in-process chain, PG advisory, `proper-lockfile`) for one owner | `vault/lock.ts` |
| **Duplicated (by design)** | Writer-prefix rules in TS and Rust, kept aligned by a shared JSON case table | AGENTS.md, `writer-cases.json` |
| **Duplicated** | Two GitHub integrations + a PAT fallback + webhook + cron, for repo access that a deploy key or credential helper also gives | `utils/github-*.ts`, README § GitHub App setup |
| **Half-done** | Mesh follow-ups still open: no peer revocation, no enrol UI (CLI on the server shell), files that existed before attach are not scanned, device↔device sync needs a pairwise enrol | ADR-020 "Known limits" (1)–(11) |
| **Half-done** | ADR-002 is still `accepted` with "to be superseded"; ADR-018's migration steps are a "fog item" | ADR-002:3, ADR-018:59 |
| **Stale docs** | `rethink-sync.md` still lists "wire apply→transport; iroh when allowBuilds ok" as remaining. Both are done: `write.ts:149-153` → `publishLocalMeshNote`, iroh in Rust | `rethink-sync.md:17-18` |
| **Stale docs** | `sync-architecture.md` says H1–H3 "Landed uncommitted on working tree" | line 157 |
| **Stale docs** | AGENTS.md calls `packages/db` and `packages/editor-blocks` "empty shells". They hold about 1 k and 3.4 k LOC, tests included. `monorepo.md` omits `packages/cli`, `packages/kanban` and `crates/`, and AGENTS.md omits the first two | AGENTS.md § Monorepo layout |
| **Over-engineered for 1 owner** | Org/invitation model, instance-admin console (15 routes, ~1 k LOC UI), GitHub App panel, repair tools (reset-hard, rebind orphan, session repair) | `api/admin/**`, `settings/admin*.vue` |
| **Dead (clean)** | Node daemon, TCP hub, `MESH_TCP_*`: **already gone** | `grep MESH_TCP\|startTcpMeshHub\|server/daemon` → no match |

## 2. Setup cost today (baseline to beat)

### 2.1 VPS, multi-user with GitHub (the "centralise everything" shape)

| # | Step | Kind |
| - | ---- | ---- |
| 1 | Have a VPS with Coolify installed | external prereq |
| 2 | Create a Docker Compose resource on `docker-compose.coolify.yml` | Coolify |
| 3 | Set `AUTH_DISABLED=false` | env |
| 4 | Generate `BETTER_AUTH_SECRET` | secret |
| 5 | Set `BETTER_AUTH_URL` to the generated domain | env |
| 6 | Create a GitHub App (name, slug, homepage, callback URL) | GitHub account |
| 7 | Webhook URL + generate the webhook secret | GitHub + secret |
| 8 | Tick 5 permissions and 3 events | GitHub |
| 9 | Copy the client ID, generate the client secret | secret |
| 10 | Generate a private key, flatten the PEM onto one line with `\n` | secret |
| 11 | Paste `GITHUB_APP_ID/_PRIVATE_KEY/_SLUG/_WEBHOOK_SECRET`, `GITHUB_CLIENT_ID/_SECRET` | env ×6 |
| 12 | Generate `GITHUB_SYNC_TOKEN_SECRET` | secret |
| 13 | Deploy (builds web + Rust daemon; runs Postgres migrations) | Coolify |
| 14 | First sign-up becomes admin | UI |
| 15 | Create a workspace (optionally "create GitHub repo") | UI |
| 16 | Install the App on the org, pick repos (re-approve if permissions changed) | GitHub |
| 17 | "Refresh installations" → bind one repo per workspace | UI |
| 18 | *(mesh)* Switch the workspace to mesh-live | UI |
| 19 | *(mesh, cross-network)* `COMPOSE_PROFILES=relay`, give port 3340 a domain, set `FLUFFMIND_RELAY_URL`, optionally fill `access.allowlist` | Coolify + file |
| 20 | *(mesh)* Run `fluffmind-daemon ticket` in the `sync` container shell, then `enrol` on each device | shell |

**Totals:** 17 to 20 steps. **3 to 4 containers** (web, sync, postgres, relay), **4 volumes**, **4 ports** (3000 and 3340 public; 8787 and 5432 internal), **5 hand-made secrets** + 2 that Coolify generates, **about 24 env vars** on `web`, **2 GitHub integrations**. Git must be installed in the image.

VPS "solo" (auth off) takes **3 steps**, but it is **unauthenticated on a public URL** (hazard above), and Postgres and `sync` still run.

### 2.2 One laptop (portable)

| # | Step |
| - | ---- |
| 0 | Install Git (prereq; the launcher refuses to start without it) |
| 1 | Download the archive for your OS, unzip |
| 2 | `./bin/fluffmind start --vault /path` |

The 3 steps hide a trap:

- With the daemon on (the default), edits fork into `writers/device/solo/` and there is no publish UI.
- With `--no-daemon`, every save is a Git commit, and a project `foam/` folder gets a nested `.git`.

Two processes and two ports (3000, 8787). Agent stdio MCP is not in the archive: it needs a repo checkout and pnpm.

## 3. Direction options

All three keep the same product core: raw Markdown on disk, wikilinks + graph + keywords/frontmatter, the block editor, boards, and MCP and agent access.

### Option A — Lean core: files first, one process, Git as optional snapshot (**recommended**)

```mermaid
flowchart LR
  subgraph One["fluffmind (one Nitro build)"]
    UI["Web UI"] --> API["Vault API + MCP + agent API"]
    API --> V1[(vault A)]
    API --> V2[(vault B …)]
    API -. "optional, debounced" .-> Snap["git snapshot:<br/>commit (+ pull --rebase / push)"]
  end
  Conf["fluffmind.json<br/>vaults: name → path (+ remote)<br/>owner secret, agent tokens (hashed)"] --> One
  Snap -.-> Remote["any git remote<br/>(deploy key / PAT)"]
```

- **Kept**: Nuxt app, vault engine, editor, boards, graph, MCP (HTTP + stdio, with stdio shipped in the archive), agent REST and CLI, content roots, `VAULT_READONLY`, the atomic writer.
- **Removed or parked**:
  - Postgres, Drizzle, Better Auth orgs and invitations, the GitHub OAuth App and GitHub App, the webhook and collaborator cron, the admin panels.
  - The PG and file locks, which become an in-process mutex.
  - mesh-live, `writers/` and publish, `DaemonMeshTransport`, the `sync` and `relay` services.
  - The Rust crate goes to tag `archive/mesh-2026-11`.
- **Merged**:
  - "Workspace" becomes "vault entry in a config file".
  - git-live becomes a per-vault `git: off | commit | sync` snapshot (default `off`).
  - When the folder is inside a Git work tree, the snapshot uses that tree; it never runs a nested `git init`.
- **Auth**: one owner secret (`FLUFFMIND_SECRET`) gives a session cookie. Agent and MCP tokens are hashed in the config. The server **refuses a non-loopback bind without a secret**. Optional `trust-proxy` mode for forward-auth (Coolify/Authelia/Tailscale) — see D3.
- **Setup after**: VPS **3 steps** (Coolify resource on the `Dockerfile`, set `FLUFFMIND_SECRET`, deploy; vaults are added in the UI or config). 1 container, 1 volume, 1 port, 1 secret, 0 external accounts (a git credential only if you want push). Laptop **2 steps** (unzip, `fluffmind start --vault …`). Git is optional.
- **One binary/container for both shapes?** One build artifact with two wrappers (Docker image, portable archive). They differ only in config.
- **Solo minimum**: no auth, loopback only, local files. **VPS minimum**: owner secret + N vaults.
- **Sync**: becomes optional and git-based (snapshot). Multi-device live sync is deferred. Users can rely on Git or an external file sync (e.g. Syncthing) meanwhile.
- **Migration**: see § 5.
- **Cost**: M overall (mostly deletion). See the slices in § 4.
- **Risks**:
  1. Multi-human collaboration on the VPS is gone unless D2 says otherwise.
  2. Live multi-device sync regresses for anyone already on mesh-live (believed to be only the owner).
  3. Parking months of Rust work is a sunk-cost call the owner must accept.

### Option B — Rust core: one native binary

```mermaid
flowchart LR
  subgraph Bin["fluffmind (single Rust binary)"]
    SPA["embedded SPA (Nuxt generate)"] --> R["axum: vault API, index, graph, MCP, auth"]
    R --> Vs[(vaults)]
    R -. optional .- Mesh["iroh mesh (existing crate)"]
  end
```

- **Kept**: the Rust crate (it grows into the server), the UI as a static SPA, the iroh mesh as a built-in option.
- **Removed**: the Node runtime in production, Postgres, Better Auth, the GitHub App, admin.
- **Merged**: the vault engine (TS → Rust), MCP (TS SDK → `rmcp`), auth, the writer-prefix rules (one copy).
- **Setup after**: VPS 3 steps (one ~15 MB static image). Laptop 2 steps (one file, no Node, no Git).
- **Migration**: same as A, plus the UI must drop SSR-only routes and server utilities.
- **Cost**: **L to XL**. The port covers about 2.5 k LOC of vault engine, about 1 k of agents and MCP, and auth. Nuxt moves to SPA mode. Two stacks run in parallel until parity.
- **Risks**: a rewrite while the product still lacks basics (publish UI, onboarding). Two languages remain for the UI. It slows feature work for months.

### Option C — Prune in place: keep the stack, finish mesh, drop git-live

```mermaid
flowchart LR
  web["Nuxt (auth, orgs)"] --> pg[(Postgres or SQLite)]
  web --> sync["Rust daemon (mesh-live only)"]
  sync -.-> relay["iroh-relay"]
  web --> vault[(workspaces)]
```

- **Kept**: Better Auth orgs, the daemon, iroh, `writers/` + publish (with a UI added).
- **Removed**: git-live (supersede ADR-002), the GitHub App + webhook + cron (keep PAT/deploy-key export), the admin repair tools that served git-live.
- **Merged**: one live path (mesh) and one lock (none needed for mesh).
- **Setup after**: VPS about 8 steps, 3 to 4 services, about 3 secrets. Laptop 2 steps, but users still have to learn drafts and publish.
- **Cost**: M (publish UI, auto-publish for solo, migrating git-live workspaces, SQLite option).
- **Risks**: the complexity the owner wants to escape stays (two runtimes, relay, enrolment, signed entries). The `writers/` draft model is still a tax on a single owner.

### Side-by-side

| | Today | **A — Lean core** | B — Rust core | C — Prune in place |
| --- | --- | --- | --- | --- |
| VPS steps / services / secrets | ~20 / 3–4 / 5 | **3 / 1 / 1** | 3 / 1 / 1 | ~8 / 3–4 / ~3 |
| Laptop steps / processes | 3 (+Git) / 2 | **2 / 1** | 2 / 1 | 2 / 2 |
| Runtimes | Node + Rust + PG | Node | Rust (+ browser) | Node + Rust (+DB) |
| Live multi-device sync | mesh (beta) | deferred (git snapshot) | built-in option | mesh |
| Multi-user on VPS | yes | no (owner + agents) — D2 | no — D2 | yes |
| Cost | — | **M** | L–XL | M |
| Main risk | — | lose collab/mesh | rewrite stall | keeps complexity |

## 4. Recommendation — option A, in shippable slices

Each slice ships alone, keeps CI green and leaves both shapes working.

| # | Slice | Size | Acceptance |
| - | ----- | ---- | ---------- |
| **S0** | **Safety now (any option)**: (a) refuse to start on a non-loopback host when auth is off, unless `FLUFFMIND_ALLOW_OPEN=1`; Coolify docs stop advertising open "solo mode". (b) `ensureWorkingCopy` never `git init`s a folder inside an existing work tree (`git rev-parse --is-inside-work-tree`); it uses that tree or skips Git. (c) Portable launcher defaults to `--no-daemon` until a publish path exists. | S | Coolify with auth off and the default env fails fast with a clear message. A `<repo>/foam` vault gets no nested `.git` (unit test). A portable edit of `foo` changes `foo.md`. |
| S1 | **Git off the save path**: save = atomic write + index invalidate. A per-vault `git: off\|commit\|sync` setting runs a debounced snapshot (e.g. 2 min idle, plus a "Snapshot now" button). On a push conflict: keep the local commit and show "diverged" in `SyncStatusBar`. Locks shrink to an in-process mutex. | M | A save makes no Git call. The snapshot commits within the window. A rejected push shows "diverged" and loses no data. `lock.ts` PG/file paths are deleted. |
| S2 | **Vaults from config, not Postgres**: `fluffmind.json` (or `FLUFFMIND_VAULTS`) maps name → path (+ remote, git mode, content roots). Vault switcher in the UI. "Add vault" form for the owner. | M | One process serves ≥ 2 vaults. Switching keeps the URL scheme. No `DATABASE_URL` is needed. |
| S3 | **Owner auth**: `FLUFFMIND_SECRET` + session cookie. Agent and MCP tokens hashed in the config (reuse `agent-tokens.ts` hashing). Optional `trust-proxy` header mode (D3). | S–M | Without a secret, only loopback binds. With it, every API route needs a session or a token (route test). |
| S4 | **One container, one archive**: compose and Coolify files keep only `web` + 1 volume. The archive drops the daemon and ships `mcp:stdio` as `bin/fluffmind mcp`. | S | `docker compose up` starts 1 service. Portable smoke runs start → save → stop with 1 process. |
| S5a | **Migration tool**: `fluffmind migrate-from-v1` reads Postgres `workspace_config` once and writes `fluffmind.json`. It flattens `writers/` drafts (see § 5). | S–M | Dry-run report, then apply. It is idempotent and never deletes a file. |
| S5b | **Delete**: Better Auth/orgs/invitations, `packages/db`, GitHub App/OAuth/webhook/cron, admin pages and routes, mesh-live/writers/publish/`integrations/mesh`, `sync`/`relay` stages, the Rust CI job. Tag `archive/mesh-2026-11` first. Mark ADR-002/006/007/009/013/014/015/016–020 superseded by ADR-021. | M (mostly deletion) | `pnpm lint typecheck test build` green. Env var count ≤ 8 in `.env.example`. AGENTS.md and `monorepo.md` match the tree. |
| S6 | *(later, only on real need)* Sync add-on: revive the daemon as an optional sidecar on plain paths (LWW + conflict copies, no `writers/` layout). It needs its own PRD. | L | — |

Order: S0 → S1 → S2 → S3 → S4 → S5a → S5b. S0 is a few hours and is independent of the decision.

### Not to build

- No SQLite or Postgres "just for users" until D2 says "others must log in".
- No new GitHub integration (App, OAuth, webhook). A git remote + credential is enough.
- No admin console, invitations or roles.
- No CRDT or same-note collaboration.
- ~~No porting the server to Rust (option B) while the core UX gaps are open.~~ Overridden 2026-12-07: the owner chose option B; the port follows [[../../plans/PLAN-043-rust-core|PLAN-043]] (strangler, parity gates, Node feature freeze).
- No new sync protocol in S1–S5. The snapshot is `git add -A && commit && pull --rebase && push`, nothing more.
- No Electron/Tauri shell (vision non-goal stays). Amended 2026-12-09 (owner): a system WebView window inside the binary is allowed, [[../decisions/ADR-027-native-desktop-window|ADR-027]]; Electron and the Tauri framework stay out.

## 5. Migration path for existing vaults and workspaces

| What exists | Where | Migration (S5a) |
| ----------- | ----- | --------------- |
| Auth-off vault | `VAULT_PATH` | Nothing. It becomes the `default` entry. Its `.git` (if any) is used for snapshots. |
| Hosted workspaces | `WORKSPACES_ROOT/<orgId>/` + `workspace_config` | One-shot export to `fluffmind.json` (`name = org slug`, path, remote, content roots). Folders stay where they are. |
| GitHub App / PAT links | `workspace_github_link`, `github_app_installation` | Replaced by a git credential (SSH deploy key or PAT in the remote URL / credential helper). The tool lists which vaults need one. |
| Mesh-live drafts | `writers/<kind>/<id>/…` | Flatten: if the canonical file is missing, move the draft there. If the canonical file is newer, keep both as `name.conflict-<writer>.md`. Report each case. Never delete. |
| Agent / MCP tokens | `workspace_agent_token` (hashed) | Re-issue (hashes cannot be exported as secrets). The CLI prints the new config snippet. |
| Daemon state | `sync-data`, `data/daemon/` | Ignored. Kept on disk until the operator removes it. |
| Users / members | Postgres | Dropped (owner only). Export a CSV for the record before removal. |

## 6. Risks and open questions

- **Collaborators** (D2): if another human must edit on the VPS, A needs a "users" slice. The smallest version is a list of hashed passwords in the config, still without orgs or invitations.
- **neomind memory** already syncs over its own iroh mesh. Under A, FluffMind just opens that folder. Sharing one sync engine stays "soft", as before (rethink-sync).
- **Concurrent edits** between laptop and VPS under git snapshot: a single owner rarely edits the same note on both within one window. A conflict shows as "diverged" and never overwrites.
- Not measured in this audit: archive size, cold-start time, memory use. Measure them in S4.

## References

- [[rethink-sync|Rethink sync]], [[sync-architecture|Sync architecture]], [[vault-engine|Vault engine]], [[monorepo|Monorepo layout]]
- [[../decisions/index|ADR index]] (ADR-002, 006, 007, 009, 013–020)
- `prd/PRD-023`…`PRD-042`, `README.md` § Quick start / Deploying / GitHub App setup
- Code: `apps/web/server/utils/auth.ts`, `apps/web/server/vault/{write,lock}.ts`, `packages/integrations/src/git.ts`, `apps/web/app/composables/useNoteAutosave.ts`, `docker-compose.coolify.yml`, `scripts/portable/`
