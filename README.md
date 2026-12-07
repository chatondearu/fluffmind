# Fluffmind

**The fluffy, open-source second brain.**

Self-hostable personal knowledge management — an open-source alternative to Obsidian.
Your notes stay plain markdown + wikilinks on disk (no lock-in). Fluffmind adds a
modern web UI, sync (legacy Git-live or mesh-live — [PRD-042](./prd/PRD-042-sync-rethink.md)),
and an MCP bridge for AI agents. Git remains history, backup, and GitHub interop.

[Docs](https://chatondearu.github.io/fluffmind/) · [Project board](https://github.com/users/chatondearu/projects/3) · [Milestones](https://github.com/chatondearu/fluffmind/milestones) · [Releases](https://github.com/chatondearu/fluffmind/releases)

---

## Why Fluffmind

- **Your files, forever** — markdown + frontmatter in Git are the only source of truth. Compatible with Foam/Obsidian vaults; walk away anytime.
- **Block editor that feels modern** — Notion-style drag & drop, built from scratch (no third-party editor framework).
- **Sync that just works** — dual-mode live path: legacy **Git-live** or **mesh-live**
  (`SYNC_MODE` / workspace `sync_mode`; [PRD-042](./prd/PRD-042-sync-rethink.md)).
  Mesh drafts use writer prefixes + explicit publish; Git stays backup/interop.
- **Workspaces when you need them** — multi-account auth (Better Auth + Postgres), with permissions from GitHub collaborators or managed manually.
- **AI-ready** — MCP server (stdio or HTTP) so agents can search, read, write, and traverse your vault.
- **100% web** — same app locally or on a public server. Portable solo package: unzip and run, no Docker/Postgres.

**Stack:** Nuxt 3 · pnpm + Turborepo · Reka UI · UnoCSS · Material Design 3 · Drizzle · Postgres · Better Auth · MCP

---

## Quick start

### Portable solo (no Docker, no Postgres)

Download a release for your OS from [Releases](https://github.com/chatondearu/fluffmind/releases)
(`fluffmind-darwin-arm64.tar.gz`, `linux-x64`, `win-x64`, …), unzip, then:

```sh
./bin/fluffmind start                    # background — close the terminal freely
./bin/fluffmind status
./bin/fluffmind stop

./bin/fluffmind                          # foreground (Ctrl+C to stop)
./bin/fluffmind start --vault /path/to/notes
./bin/fluffmind start --vault /path/to/notes --readonly
./bin/fluffmind start --port 3456 --no-open
```

Requires **Git on PATH**. Node is embedded. Auth/Postgres are disabled.
`--readonly` (or `VAULT_READONLY=true`) rejects note/folder mutations with HTTP 403.
Background PID/log: `data/fluffmind.pid` / `data/fluffmind.log`.

By default a save writes the note's own file (editing `foo` changes `foo.md`) and commits
it to the vault's Git repo. The default `<package>/vault` and any empty vault folder are
`git init`ed for you; a non-empty `--vault` folder that is not a repo is not (set
`VAULT_GIT_INIT=1` to adopt it), and a vault folder that already
sits inside a Git repo (e.g. `<project>/foam`) never gets a nested `.git`. In both cases
Fluffmind writes the files and leaves commits to you.
The app listens on `127.0.0.1`; there is no login, so `--host` with a non-loopback address is
refused unless `FLUFFMIND_ALLOW_OPEN=1`.

**Sync daemon sidecar (experimental, `--daemon`)** ([ADR-020](./foam/decisions/ADR-020-rust-daemon-iroh-transport.md)):
each archive bundles `bin/fluffmind-daemon`. With `--daemon`, the launcher starts it on
`127.0.0.1:8787`, waits for `/health`, points the UI at it (`NUXT_PUBLIC_DAEMON_URL`) and stops
it with the app. Saved notes then land under `<vault>/writers/device/solo/…` with no Git commit
per save, and nothing publishes them back to the original note yet — that is why it is off by
default. The node key and mesh state live in `data/daemon/`, the log in
`data/fluffmind-daemon.log`. `--daemon-port <n>` moves the port, and `--readonly` never starts
the daemon (its HTTP API does not honour `VAULT_READONLY`). A crashed launcher can leave the
daemon running: the next `start`/`stop` reaps it (Windows: Ctrl+C in `run` mode skips cleanup,
same recovery).

Build a package locally:

```sh
pnpm install
pnpm package:portable                    # current OS/arch
pnpm package:portable -- --target all  # or darwin-arm64|linux-x64|…
# The daemon is a host-native Rust build: it needs cargo for the current target; other
# targets need `--daemon-bin <cross-built binary>`, or `--no-daemon` to skip it.

# Then from the repo (uses dist/portable/fluffmind-<os>-<arch>/):
pnpm portable:start                      # background
pnpm portable:status
pnpm portable:stop
pnpm portable:start -- --vault /path/to/notes --port 3456 --readonly
```

Artifacts land in `dist/portable/`.

### Dev (fastest inner loop)

```sh
pnpm install
VAULT_PATH=/absolute/path/to/a/markdown/vault pnpm --filter @fluffmind/web dev

# Browse without allowing writes:
VAULT_PATH=/absolute/path/to/a/markdown/vault VAULT_READONLY=true pnpm --filter @fluffmind/web dev
```

### Docker

```sh
cp .env.example .env   # set VAULT_PATH to a real markdown vault + FLUFFMIND_DAEMON_TOKEN
./scripts/stack-local.sh
```

Or manually: `docker compose up --build`. Opens http://localhost:3000 with Postgres +
hot-reload dev server inside the container.

### Deploying (Coolify)

`docker-compose.coolify.yml` is meant to be used as a Coolify "Docker Compose" resource.
`DATABASE_URL` is wired automatically to the Compose Postgres service — you normally
only set the variables below in Coolify’s Environment UI.

Auth is **on** by default (`AUTH_DISABLED=false`): a Coolify instance has a public domain,
and with auth off anyone who finds it can read and write the vault. With auth off, `web`
refuses to start on a non-loopback host or a public URL, and logs how to enable auth.
`FLUFFMIND_ALLOW_OPEN=1` overrides that check; set it only if something else (VPN, auth
proxy) already guards the domain. For a single-user setup without auth, use the portable
package on your own machine instead.

**Variables (Better Auth):**

| Variable | Required | Notes |
| -------- | -------- | ----- |
| `AUTH_DISABLED` | default `false` | Keep `false` on a public domain |
| `BETTER_AUTH_SECRET` | yes | ≥ 32 random bytes (`openssl rand -base64 32`) |
| `BETTER_AUTH_URL` | yes | Public URL, e.g. `https://fluffmind.example.com` (no trailing slash) |
| `GITHUB_CLIENT_ID` / `GITHUB_CLIENT_SECRET` | for GitHub login | GitHub **OAuth App** (identity) |
| `GITHUB_SYNC_TOKEN_SECRET` | recommended | Encrypts workspace PAT links at rest |
| `SYNC_MODE` | optional | Solo / auth-off live path: `git-live` (default) or `mesh-live` ([PRD-042](./prd/PRD-042-sync-rethink.md)). Auth-on uses per-workspace `sync_mode`. |
| `FLUFFMIND_DAEMON_URL` / `FLUFFMIND_DAEMON_TOKEN` | wired by compose | Base URL (+ bearer) of the Rust `fluffmind-daemon` ([ADR-020](./foam/decisions/ADR-020-rust-daemon-iroh-transport.md)). In the Coolify stack these point at the `sync` service and the token is generated: leave them alone. Nuxt pushes vault config and mesh-live changes to it; the daemon syncs with peers over iroh. Peers join with `fluffmind-daemon ticket` / `enrol`. Server-side only. |
| `FLUFFMIND_RELAY_URL` | optional | Public URL of your `iroh-relay` (see **Relay** below); read by `sync`. n0 public relays are a dev fallback when unset. |
| `FLUFFMIND_MESH_DIRECT` / `FLUFFMIND_SYNC_INTERVAL_SECS` / `SYNC_WRITER_DEVICE` | optional | `sync` tuning: no-relay LAN mode, fallback pull interval (default 60 s), writer device id (default `solo`; also read by `web`). |

**Sync service.** The compose file also runs `sync`: the Rust `fluffmind-daemon`
([ADR-020](./foam/decisions/ADR-020-rust-daemon-iroh-transport.md) §9), built from the
Dockerfile `daemon` target (static musl). It is a separate service from `web`, mounts the same
`vault-data` / `workspaces-data` volumes plus `sync-data` (its node key — the peer identity;
**keep this volume**), and has no public domain: `web` reaches it at `http://sync:8787` with a
bearer token Coolify generates (`SERVICE_PASSWORD_SYNC`). Git-live workspaces ignore it; it
only serves `mesh-live` ones. `SYNC_WRITER_DEVICE` (optional) is passed to both services.
Enrol a device with `fluffmind-daemon ticket` / `enrol` against the daemon.

**Relay (optional, off by default).** For peers on different networks, self-host an
`iroh-relay` (same version as the `iroh` pin in `crates/fluffmind-daemon/Cargo.toml`): set
`COMPOSE_PROFILES=relay` in Coolify so the `relay` service starts, give it the domain Coolify
generates for port 3340 (the proxy terminates TLS; the relay itself speaks plain HTTP — never
publish it without a proxy), then set `FLUFFMIND_RELAY_URL` to that `https://…` URL for the
`sync` service and for portable daemons. Locally: `docker compose --profile relay up`.
The relay serves any iroh endpoint by default (traffic stays end-to-end encrypted, but anyone
can use its bandwidth); to restrict it, list your devices' endpoint ids in
`access.allowlist` in `deploy/iroh-relay.toml`.

GitHub OAuth App callback URL: `{BETTER_AUTH_URL}/api/auth/callback/github`.  
First signup on an empty instance becomes admin and can create the first workspace.

**GitHub App (optional):** for multi-workspace / multi-repo autonomy without pasting
PATs, follow [GitHub App setup (self-hosted)](#github-app-setup-self-hosted) below.

**Webhooks:** point GitHub at `POST {BETTER_AUTH_URL}/api/webhooks/github` (push +
installation events when using a GitHub App).

**Schema:** with `AUTH_DISABLED=false`, the container entrypoint applies Drizzle
migrations automatically (with retries until Postgres accepts connections). Auth-off
runs skip this. New SQL under `packages/db/drizzle/` is applied on the next
auth-enabled deploy.

Health check: `GET /api/health` (used by Docker healthcheck). With auth on, the
web service waits for Postgres to be healthy before starting.

### GitHub App setup (self-hosted)

Fluffmind uses **two** GitHub integrations on purpose:

| Integration | Env | Role |
| ----------- | --- | ---- |
| **OAuth App** | `GITHUB_CLIENT_ID` / `GITHUB_CLIENT_SECRET` | User **login** only |
| **GitHub App** | `GITHUB_APP_*` | **Repo access** for workspaces (clone/push + collaborator sync) |

With a GitHub App configured, an org admin installs it once, then each Fluffmind
**workspace** binds **one repository** under Settings → workspace (mode `app`). No
per-workspace PAT. One installation can back many workspaces (one repo each).

When creating a workspace, owners can optionally tick **Créer un dépôt GitHub** to
create and link a new repository (default name `fluff-<slug>`, private) in one step.
You can still link an existing repo instead. If GitHub creation fails, the workspace
is still created — retry from **Settings → workspace** via **Créer un dépôt**.

> **Operators:** after adding the **Administration** permission below, **re-approve**
> the App installation on GitHub so the new scope takes effect.

See also: [Docs → GitHub App setup](https://chatondearu.github.io/fluffmind/guide/github-app-setup)

#### 1. Create the GitHub App

1. GitHub → **Settings → Developer settings → GitHub Apps → New GitHub App**
   (user or org that will own the App credentials for this Fluffmind instance).
2. **GitHub App name** / slug — remember the slug (`GITHUB_APP_SLUG`).
3. **Homepage URL:** your public Fluffmind URL (`BETTER_AUTH_URL`).
4. **Callback URL** (user authorization / OAuth — required for GitHub login):

   ```text
   {BETTER_AUTH_URL}/api/auth/callback/github
   ```

   Example: `https://fluffmind.example.com/api/auth/callback/github`.

   After creating the App, copy its **Client ID** and generate a **Client secret** →
   `GITHUB_CLIENT_ID` / `GITHUB_CLIENT_SECRET`. (Alternatively use a separate GitHub
   **OAuth App** with the same callback URL.)
5. **Webhook:**
   - Active: yes
   - Webhook URL: `https://<your-fluffmind-host>/api/webhooks/github`
   - Webhook secret: generate one → `GITHUB_APP_WEBHOOK_SECRET` (preferred) or
     `GITHUB_WEBHOOK_SECRET`
6. **Permissions** — full checklist in
   [Docs → GitHub App setup](https://chatondearu.github.io/fluffmind/guide/github-app-setup):

   | Scope | Permission | Access | Required |
   | ----- | ---------- | ------ | -------- |
   | Repository | Contents | Read & write | yes |
   | Repository | Metadata | Read | yes |
   | Repository | Members | Read | yes |
   | Repository | Administration | Read & write | recommended (create repos) |
   | Account | Email addresses | Read | recommended (login email) |

   Subscribe to events: **Push**, **Installation**, **Installation repositories**.
   Fluffmind **Settings** shows a live ✓ / ○ checklist via `GET /api/github/app/status`.

7. Create the App → note **App ID** (`GITHUB_APP_ID`).
8. **Generate a private key** → download the `.pem` → store as
   `GITHUB_APP_PRIVATE_KEY` (in Coolify / `.env`, put the PEM on one line with `\n`
   for newlines).
9. Under **Install App**, you will install on the org/user after Fluffmind env is set
   (or use Fluffmind Settings → « Installer l’application » once `GITHUB_APP_SLUG` is
   set).

#### 2. Coolify / env

Set on the Fluffmind instance (in addition to Better Auth):

```sh
# Login — Client ID/secret from the GitHub App (or a separate OAuth App)
GITHUB_CLIENT_ID=Iv1.xxxxxxxx
GITHUB_CLIENT_SECRET=xxxxxxxx
# Callback on GitHub must be: {BETTER_AUTH_URL}/api/auth/callback/github

GITHUB_APP_ID=123456
GITHUB_APP_PRIVATE_KEY="-----BEGIN PRIVATE KEY-----\n...\n-----END PRIVATE KEY-----\n"
GITHUB_APP_SLUG=your-app-slug
GITHUB_APP_WEBHOOK_SECRET=your-webhook-secret
```

Redeploy. `GET /api/github/app/status` should report configured when ID + private key
are present. GitHub login appears on `/login` when the client ID/secret are set.

#### 3. Install on the org and bind repos

1. Sign in as a workspace **owner**.
2. **Settings → workspace** → if the App is configured, use **Installer l’application**
   (or open `https://github.com/apps/<slug>/installations/new`).
3. On GitHub, choose the org/user and which repositories the App may access.
   Prefer **All repositories** so new repos created from Fluffmind are covered
   automatically. With **Only select repositories**, you must re-add each new repo
   to the installation (or re-approve access) after creation.
4. Back in Fluffmind: **Actualiser les installations** → pick installation → pick
   **one repo per workspace** → link (mode App), or use **Créer un dépôt GitHub** when
   creating a workspace.
5. For each additional workspace: create it in Fluffmind with the optional GitHub
   checkbox, use **Créer un dépôt** in Settings if linking failed, or bind an
   existing repo the same way as step 4.

After linking, collaborator sync and git push/pull use short-lived **installation
tokens** (no PAT stored for that workspace). PAT « Fallback » remains available if the
App is unset.

See also: ADR-009, PRD-033, `apps/web/AGENTS.md` (env details).

---

## MCP (AI agents)

Fluffmind exposes vault tools over [Model Context Protocol](https://modelcontextprotocol.io):

| Tool | Description |
| ---- | ----------- |
| `get_workspace` | Confirm bound workspace + token scope |
| `search_notes` | Search by title or id |
| `read_note` | Read markdown + frontmatter |
| `write_note` | Create/update via `writeToWorkspace` (write scope) |
| `list_backlinks` | Incoming wikilinks |
| `get_graph` | Vault link graph |
| `create_task` | Append `- [ ]` task (write scope; default `inbox/tasks`) |

### Remote HTTP (workspace tokens)

1. As workspace **owner**, open **Settings → workspace → MCP**.
2. Enable MCP and create a named token (`read` or `write`).
3. Point your client at `/api/mcp` with the Bearer secret:

```json
{
  "mcpServers": {
    "fluffmind": {
      "url": "https://your-host/api/mcp",
      "headers": {
        "Authorization": "Bearer fm_mcp_…"
      }
    }
  }
}
```

### Local (stdio)

For Claude Code, Cursor, or other stdio MCP clients on the same machine:

```sh
VAULT_PATH=/absolute/path/to/your/vault pnpm --filter @fluffmind/web mcp:stdio
```

Example Cursor config (`.cursor/mcp.json`):

```json
{
  "mcpServers": {
    "fluffmind": {
      "command": "pnpm",
      "args": ["--filter", "@fluffmind/web", "mcp:stdio"],
      "env": {
        "VAULT_PATH": "/absolute/path/to/your/vault"
      }
    }
  }
}
```

More detail: [`apps/docs/guide/mcp.md`](./apps/docs/guide/mcp.md).

---

## Releasing

GitHub Releases are produced by [`.github/workflows/release-portable.yml`](.github/workflows/release-portable.yml).

1. Push a version tag: `git tag v0.1.0 && git push origin v0.1.0`
2. The workflow builds portable archives on four runners (`darwin-arm64`, `darwin-x64`, `linux-x64`, `win-x64`), each with its `fluffmind-daemon` sidecar built natively (`linux-x64` is static musl), runs a launcher smoke (`scripts/portable-smoke.mjs`), and attaches the archives, the standalone `fluffmind-daemon-<target>` binaries and `SHA256SUMS` to the release.
3. Or run the workflow manually (**Actions → Release portable → Run workflow**) without creating a GitHub Release (artifacts only). Tag pushes both build **and** publish a Release.

Each asset is an unzip-and-run solo package (embedded Node 22, no Postgres). See [Portable solo](#portable-solo-no-docker-no-postgres) above for end-user instructions.

Local dry-run (current machine only):

```sh
pnpm package:portable -- --target current
# → dist/portable/fluffmind-<os>-<arch>.tar.gz|.zip
```

---

## Status & docs

MVP + post-MVP UX are shipped, including distributed workspace lock (P7a) and portable solo packaging (P8a). Sync rethink ([PRD-042](./prd/PRD-042-sync-rethink.md) / PLAN-042) is in progress: mesh-live mode, writer prefixes, publish, and hosted WS invalidate are landing; the iroh mesh transport lives in the Rust daemon (#151); packaging and migrate UX follow. Multi-disk scale-out and static publish remain deferred under epic [#28](https://github.com/chatondearu/fluffmind/issues/28).

| Doc | Purpose |
| --- | ------- |
| [`design-rationale.md`](./foam/product/design-rationale.md) | Why the architecture looks like this |
| [`DESIGN.md`](./DESIGN.md) | Design system for the UI (tokens, components, accessibility) |
| [`AGENTS.md`](./AGENTS.md) | Conventions and gotchas for humans & agents |
| [Project board](https://github.com/users/chatondearu/projects/3) | Current work |
| [Milestones](https://github.com/chatondearu/fluffmind/milestones) | P0 → P7 history |
