# Fluffmind

**The fluffy, open-source second brain.**

Self-hostable personal knowledge management — an open-source alternative to Obsidian.
Your notes stay plain markdown + wikilinks on disk (no lock-in). Fluffmind is **one
program**, `fluffmind`: a modern web UI, the vault API, the link graph and search, an MCP
bridge for AI agents, and accounts when you want them ([ADR-021](./foam/decisions/ADR-021-rust-core-single-binary.md)).

[Website](https://chatondearu.github.io/fluffmind/) · [Docs](https://chatondearu.github.io/fluffmind/docs/) · [Milestones](https://github.com/chatondearu/fluffmind/milestones) · [Releases](https://github.com/chatondearu/fluffmind/releases)

---

## Why Fluffmind

- **Your files, forever** — your notes are markdown + frontmatter files on disk, not rows in a database. Compatible with Foam/Obsidian vaults; walk away anytime. Note history and Recently deleted are kept apart, in the data directory (`history.db`).
- **Block editor that feels modern** — Notion-style drag & drop, built from scratch (no third-party editor framework).
- **One binary** — the same `fluffmind` on a laptop (no account) and on a VPS (one container, users and teams). No Node, Postgres or Git needed to run it.
- **Git when you want it** — a save writes the file only; a vault can take a Git snapshot (`commit`, or `sync` to a remote) with the host's `git`.
- **History built in** — earlier versions of each note and a Recently deleted view, without Git. Keep a backup of your notes all the same.
- **AI-ready** — MCP (HTTP with a token, or stdio) and an agent REST API so agents can search, read, write and traverse your vault.

**Stack:** Rust (axum, SQLite) · Nuxt SPA (Vue 3, Reka UI, UnoCSS) embedded in the binary · pnpm + Turborepo for the UI

---

## Quick start

### Homebrew (macOS, Linux x86-64)

```sh
brew tap chatondearu/fluffmind https://github.com/chatondearu/fluffmind
brew install fluffmind
fluffmind              # opens the app on http://127.0.0.1:8788: its own window on macOS, your browser on Linux (window: § Laptop, desktop archive)
```

The tap is this repository (`Formula/fluffmind.rb`); it installs the binary of the newest
release, pre-releases included. The formula is bumped for each release
(`scripts/bump-formula.sh`, [RELEASING.md](./RELEASING.md) step 5); then
`brew update && brew upgrade fluffmind` installs it. Why Homebrew on macOS: the binary is not
signed by Apple, and Gatekeeper blocks it when a browser downloads it; Homebrew downloads with
`curl`, which leaves no quarantine mark, so it runs as is.

#### Start at login (`brew services`)

```sh
brew services start fluffmind   # serve now and at every login, on http://127.0.0.1:8788
brew services list              # fluffmind: started
brew services stop fluffmind    # stop it, and its start at login
```

The service runs `fluffmind serve`: loopback only, no browser at login. It runs as you, with
your `HOME`, so it uses the same data dir (`~/.fluffmind`) and vaults as `fluffmind` run by
hand. It restarts after a crash, not after a clean stop. Logs:
`$(brew --prefix)/var/log/fluffmind.log`. With the service running, `fluffmind` sees it
(`/health`) and only opens your browser on it. After `brew upgrade fluffmind`, run
`brew services restart fluffmind` to serve the new version.

An older `~/.local/bin/fluffmind` from the retired Node agent CLI (`scripts/install-cli.sh`,
no `serve` command) hides the server when `~/.local/bin` comes first in `PATH`
(`which -a fluffmind` lists both): delete it. The binary is the agent CLI now
(`fluffmind note …`).

### Laptop (2 steps, 1 file)

1. Download your archive from the [releases](https://github.com/chatondearu/fluffmind/releases)
   and unpack it (one file: `fluffmind`, or `fluffmind.exe`; on macOS also `Fluffmind.app`,
   the same program to drag into Applications):

   | OS | Archive |
   | -- | ------- |
   | macOS, Apple silicon | `fluffmind-darwin-arm64.tar.gz` |
   | macOS, Intel | `fluffmind-darwin-x64.tar.gz` |
   | Debian, Ubuntu (from 2.0.0-rc.2) | `fluffmind-linux-x64.deb` |
   | Fedora, openSUSE (from 2.0.0-rc.2) | `fluffmind-linux-x64.rpm` |
   | Other Linux x86-64 desktops, nothing to install (from 2.0.0-rc.2) | `fluffmind-linux-x64.AppImage` |
   | Linux x86-64, its own window (needs WebKitGTK 4.1 2.38+, glibc 2.35+; from 2.0.0-beta.7) | `fluffmind-linux-x64-desktop.tar.gz` |
   | Linux x86-64 (static, any distribution, opens the browser) | `fluffmind-linux-x64.tar.gz` |
   | Windows x86-64 | `fluffmind-win-x64.zip` |

   **Linux, the easy way:** open the `.deb` or `.rpm` and your software center installs it, with
   its menu entry and WebKitGTK. Or make the AppImage executable (file properties, or
   `chmod +x fluffmind-linux-x64.AppImage`) and run it: it brings WebKitGTK with it and offers to
   add itself to the menu. Both need glibc 2.35 or later, and updates are manual: download the
   next one.

   The Linux desktop archive is laid out for `~/.local` (`bin/fluffmind`, an app-menu entry
   and its icon): install WebKitGTK 2.38 or later first (`sudo apt install
   libwebkit2gtk-4.1-0`; Fedora `webkit2gtk4.1`, Arch `webkit2gtk-4.1`), then
   `tar -xzf fluffmind-linux-x64-desktop.tar.gz --no-overwrite-dir -C ~/.local`
   (`--no-overwrite-dir` leaves the modes of your existing folders alone) and start FluffMind
   from the app menu. The menu entry runs `fluffmind` from `PATH`, so `~/.local/bin` must be on
   it (most distributions add it at login). Without WebKitGTK it does not start at all
   ("libwebkit2gtk-4.1.so.0: cannot open shared object file"): take the static archive instead.
   **NixOS**, from 2.0.0-beta.7:
   `nix profile install github:chatondearu/fluffmind#fluffmind-desktop` (WebKitGTK comes with
   it).

   ```sh
   # <tag>: the release's tag, e.g. v2.0.0-rc.1. Once a stable release exists,
   # releases/latest/download/<archive> always names the newest stable one.
   curl -fLO https://github.com/chatondearu/fluffmind/releases/download/<tag>/fluffmind-darwin-arm64.tar.gz
   curl -fLO https://github.com/chatondearu/fluffmind/releases/download/<tag>/SHA256SUMS
   shasum -a 256 -c SHA256SUMS --ignore-missing     # optional: check the download
   tar -xzf fluffmind-darwin-arm64.tar.gz
   ```

   **macOS:** the binary is not signed. Downloaded with a browser, macOS refuses to run it
   ("cannot be verified"): use § Homebrew, or run
   `xattr -dr com.apple.quarantine fluffmind Fluffmind.app` once. **Windows:**
   SmartScreen may warn the same way: More info → Run anyway.
2. Run it (or double-click it, or open `Fluffmind.app`): it serves on http://127.0.0.1:8788
   and opens the app on it.

   ```sh
   ./fluffmind                   # first start: creates vault `notes`, see below
   ./fluffmind --vault ~/notes   # or a folder of notes you already have
   ```

   **macOS, Windows and the Linux desktop archive:** the app opens in its own window (the
   system WebView: WebKit on macOS, WebView2 on Windows, WebKitGTK on Linux; no browser needed). Closing the window (or Cmd-Q) saves your open notes,
   then stops Fluffmind; if an edit cannot be saved, it asks first ("Close anyway" or "Stay"). Links to other
   sites, mail links and files to download open in your browser (a locked instance asks the
   browser to sign in once). `--browser` opens your browser instead of the window.
   On Linux, if GTK cannot start it opens the browser instead (logged); with no graphical
   session (no `DISPLAY` or `WAYLAND_DISPLAY`) it opens nothing and just serves. **Linux, static archive:** the app opens in your browser (that binary has no
   window); keep the terminal open while you use it, Ctrl+C stops it.

   Running it again while it runs just opens the app on it (a window on a running `fluffmind`,
   a Homebrew service for instance, closes without stopping it, and serves again itself once that
   one stops). `--no-open` (or
   `FLUFFMIND_NO_OPEN` set to anything but empty or `0`) opens nothing; `fluffmind serve` is the
   same server without it, for scripts and services.

   **Agents with the window closed:** Settings → Agents → **Agent service** keeps Fluffmind
   serving AI agents in the background and starts it at login (a macOS LaunchAgent, a Windows
   logon task or a Linux systemd user unit, registered as you; off by default; a Homebrew
   service counts as one). The window then uses it. See
   [Agent access](apps/docs/guide/agents.md#agent-service).

   **The `fluffmind` command in a terminal:** Homebrew and the Linux desktop archive put it on
   your `PATH`; for `Fluffmind.app` (moved to Applications first) or the Windows zip, click
   Settings → Agents → **Install the fluffmind command** (no admin rights: a link
   `~/.local/bin/fluffmind` on macOS, your user `PATH` on Windows), then open a new terminal. See
   [Install the command](apps/docs/guide/agents.md#install-the-command).

**Install it as an app (browser):** in Chrome or Edge, the install icon in the address bar (or
menu → Cast, save and share → Install page as app); in Safari on macOS, File → Add to Dock.
Fluffmind then opens in its own window with a Dock or taskbar icon. The window needs the server
running: start `fluffmind` first.

The first run without `--vault` creates vault `notes` in `~/Documents/FluffMind/notes`
(`~/FluffMind/notes` without a Documents folder; `FLUFFMIND_DEFAULT_VAULT` picks another
folder, an empty value none) and records it in `~/.fluffmind/fluffmind.toml`. It happens once:
a data dir that ever had a vault never gets it again. If the folder cannot be created, `serve`
warns and starts without a vault (unless `FLUFFMIND_DEFAULT_VAULT` named it: then it stops).

No account: an unlocked instance listens on loopback only. To lock it against other local
users, run `fluffmind set-pin` (6+ digits) or `fluffmind set-password` (8+ characters), then
restart `serve`. Settings and sessions live in `~/.fluffmind` (`--data-dir` /
`FLUFFMIND_DATA_DIR`). Once you add another FluffMind server to the app (remote servers), its
`fluffmind.db` also holds that server's sign-in credential, in plain: a copy or backup of the
data dir opens those servers until you sign the device out there (Settings → Security). Git snapshots: `--git commit` (or `sync`) on a folder that already is a
Git repository; `fluffmind serve --help` lists the rest.

Notes in a GitHub repository: vault menu → **Add vault…** → **Git remote** (needs `git`, and
`ssh` for a private repository). A private one (`git@github.com:owner/repo.git`) gets a deploy
key made for that vault: copy it into GitHub → repository → Settings → Deploy keys, tick
"Allow write access" so snapshots can push, then load the branches and open the vault. A public
`https://github.com/owner/repo` needs no key and only commits locally. The vault then fetches
its branch every 5 minutes and applies new commits (or, set to "Ask me", shows "New version
available" with Apply); Settings → Vault shows its state, "Check now" and the key. The private
key stays in `~/.fluffmind/keys/` (owner-only).

### VPS (3 steps, 1 container)

With Coolify, either from the **published image** (recommended: no build on your server) or
**built from this repository**:

1. Create the resource:
   - published image: a "Docker Compose Empty" resource with the content of
     [`docker-compose.coolify-image.yml`](./docker-compose.coolify-image.yml). Set
     `FLUFFMIND_IMAGE_TAG` to an exact version (e.g. `2.0.0-rc.1`): its default, `beta`, is no
     longer updated and stays on `2.0.0-beta.9`. `latest` follows stable releases once there
     is one;
   - from source: a "Docker Compose" resource on this repository with
     [`docker-compose.coolify.yml`](./docker-compose.coolify.yml) (builds the `Dockerfile`;
     pick the branch or tag to deploy).
2. Set `FLUFFMIND_ADMIN_EMAIL` (the first admin). Coolify generates the password
   (`SERVICE_PASSWORD_ADMIN`, shown in its environment UI).
3. Deploy, open the generated URL and sign in: the first start created vault `notes` at
   `/vaults/notes`, ready to use.

The image is `linux/amd64` only for now; on an ARM server, build from source.

Optional: more vaults. As an admin, open the vault switcher → **Add vault…** and pick a
folder under `/vaults` (e.g. `/vaults/work`); **Settings → Vault** then edits its name,
content roots and Git snapshots, and **Settings → Team** grants access to it. From a script,
the same with the admin API, signed in:

```sh
curl -c jar -H 'content-type: application/json' \
  -d '{"email":"you@example.com","password":"<password>"}' https://<your-url>/login
curl -b jar -X PUT -H 'content-type: application/json' \
  -d '{"path":"/vaults/work"}' https://<your-url>/api/admin/vaults/work
```

The container has two volumes: `/data` (`fluffmind.toml`, `fluffmind.db`, `history.db`) and `/vaults` (the
notes; a vault may not sit inside the data dir). The default vault goes to `/vaults/notes`
because `/vaults` exists; `FLUFFMIND_DEFAULT_VAULT` picks another folder (empty: none). If
`/vaults` is not writable (a root-owned bind mount), the server logs a warning and starts
without a vault; an explicit `FLUFFMIND_DEFAULT_VAULT` it cannot use stops the start. A vault may set `"git": "commit"` or
`"sync"` (and `"gitInit": true` for a new folder). Behind an SSO proxy, `[forward_auth]` in
`/data/fluffmind.toml` replaces passwords (`apps/docs`, deployment guide).

A vault can also come from a GitHub repository (admins: vault menu → **Add vault…** → **Git
remote**; the image ships `git` and `ssh`). FluffMind makes a deploy key for the vault: add it
to the repository (Settings → Deploy keys, "Allow write access" to push snapshots), pick the
branch, and the server clones it into a new folder under `/vaults`. Its private half stays in
`/data/keys/` and is never shown again; SSH only trusts GitHub's host keys built into the
binary. Updates: `auto` (every 5 min, rebase, `diverged` on a conflict) or `notify` (a "New
version available" banner with Apply), set in Settings → Vault, which also rotates or deletes
the key. In `fluffmind.toml` such a vault carries `remote`, `branch`, and optionally
`update = "notify"` and `update_interval` (minutes).

Plain Docker Compose works the same way: `cp .env.example .env`, set
`FLUFFMIND_ADMIN_PASSWORD` (alone: a solo password lock; with `FLUFFMIND_ADMIN_EMAIL`: team
mode), then `docker compose up --build` and open http://127.0.0.1:8788.

### Laptop + server (one window)

The app on your laptop can show a server's vaults next to its own: **Settings → Servers →
Add server**, then the server's address and your password there (plus your email on a team
server). The laptop's binary signs in as a device and keeps that credential, never the
password; the browser only talks to the laptop. Server vaults are read and written live; when
the server is unreachable they show "offline" and an edit in progress stays in the editor
until it saves. HTTPS only (or an SSH tunnel to `http://127.0.0.1:<port>`); sign the laptop
out from the server's Settings → Security. Guide: `apps/docs/guide/remote-servers.md`.

### From v1 (Node + Postgres)

`pg_dump --data-only` the v1 database to a file, then, with `VAULT_PATH` / `WORKSPACES_ROOT`
set as in v1:

```sh
fluffmind migrate-from-v1 --dump v1.sql --url https://<new-url> --dry-run   # read the report
fluffmind migrate-from-v1 --dump v1.sql --url https://<new-url>
```

It writes the vault entries, accounts (each gets a single-use set-password link), one team
per organization and the grants, flattens mesh drafts, and never deletes a file. Accounts,
vault entries and grants already present are kept, so it can run on an instance whose first
admin already exists.

#### VPS / Coolify from v1

The new compose file has one service and **no Postgres**, and it does not mount the v1
volumes (`vault-data` at `/data/vault`, `workspaces-data` at `/data/workspaces`,
`postgres-data`, `sync-data`). `/data` is now the data dir, so a vault left at `/data/vault`
would be refused (a vault may not sit inside the data dir). Do the steps in this order:

1. **Before the new version lands**, turn **off** auto-deploy on the Coolify resource (its
   Git webhook would deploy the new compose on merge, before you have the dump), and write
   down the commit it runs now (the deployment list shows it): that is your rollback.
2. **Dump the v1 database** while Postgres still runs, on the server:

   ```sh
   docker ps --format '{{.Names}}' | grep postgres        # the v1 Postgres container
   docker exec <postgres container> sh -c 'pg_dump -U "$POSTGRES_USER" --data-only "$POSTGRES_DB"' > v1.sql
   ```

   Optionally keep a copy of each volume (Coolify prefixes them with the resource id;
   `docker volume ls | grep -E 'vault-data|workspaces-data|postgres-data'`):
   `docker run --rm -v <volume>:/v -v "$PWD":/b alpine tar czf /b/<volume>.tgz -C /v .`
3. **Switch the resource to the new version** with the old note volumes mounted **under
   `/vaults`**: set the resource's Docker Compose file to
   [`docker-compose.coolify-from-v1.yml`](./docker-compose.coolify-from-v1.yml) (the
   standard file plus `vault-data` at `/vaults/vault` and `workspaces-data` at
   `/vaults/workspaces`; same volume names as v1, so Coolify reuses the existing volumes, and
   both images run as uid 1001, so the files stay writable). Set `FLUFFMIND_ADMIN_EMAIL`
   (use your v1 email: the migration then keeps that account, with the generated password,
   and still adds its teams and grants), then deploy the new commit. The instance starts in team mode with no vault yet.
4. **Migrate**, dry run first, then apply, then restart so the instance opens the new vault
   entries (`--sync-mode` only if v1 set `SYNC_MODE`):

   ```sh
   docker exec -i <fluffmind container> sh -c 'cat > /data/v1.sql' < v1.sql
   docker exec <fluffmind container> fluffmind migrate-from-v1 --dump /data/v1.sql \
     --vault-path /vaults/vault --workspaces-root /vaults/workspaces \
     --url https://<your-domain> --dry-run     # read the whole report
   docker exec <fluffmind container> fluffmind migrate-from-v1 --dump /data/v1.sql \
     --vault-path /vaults/vault --workspaces-root /vaults/workspaces \
     --url https://<your-domain>               # prints one set-password link per account
   docker restart <fluffmind container>        # or Restart in Coolify
   ```

   Send each person their set-password link (a lost one: `fluffmind password-link --user
   <email>`). Agent tokens are not migrated: re-issue them with `fluffmind token create`.
5. **Clean up later.** Coolify keeps the volumes the new compose no longer names
   (`postgres-data`, `sync-data`): delete them only once you are sure, and turn auto-deploy
   back on. The resource can stay on `docker-compose.coolify-from-v1.yml`.

**Rollback.** The migration never deletes a note and never touches Postgres or its volume;
the only change in the v1 volumes is mesh drafts moved out of `writers/` (each listed in the
report). To go back: in Coolify, set the Docker Compose file back to
`docker-compose.coolify.yml` and point the resource at the commit from step 1 (or redeploy
that deployment), which restores the v1 compose; its `web`, `postgres` and `sync` services
mount the same `vault-data`, `workspaces-data` and `postgres-data` volumes again. Notes
saved in the new version are plain files in those volumes, so v1 sees them; accounts or
grants created in the new version exist only in its `data` volume.

### Development

```sh
pnpm install
cargo run -p fluffmind-server -- serve --vault /path/to/notes   # API on :8788
pnpm run web:dev                                                 # UI with HMR on :3000, /api proxied to :8788
```

`nuxi dev` proxies `/api` to `FLUFFMIND_CORE_URL` (default `http://127.0.0.1:8788`). To try
the embedded UI instead: `pnpm build` (the SPA), then the same `serve` serves it on :8788
(a debug build reads `apps/web/.output/public` from disk).

#### Environment (dotenvx)

Optional, for maintainers: keep env values in local files encrypted with
[`@dotenvx/dotenvx`](https://dotenvx.com). They are **not committed**: every `.env*` file but
`.env.example` is gitignored, `.env.keys` (the private keys) included.

| File | Use | Variables |
| ---- | --- | --------- |
| `.env` | Local solo | `FLUFFMIND_ADMIN_PASSWORD` (optional: locks the instance) |
| `.env.host` | Local team mode | `FLUFFMIND_ADMIN_EMAIL`, `FLUFFMIND_ADMIN_PASSWORD`, `FLUFFMIND_DATA_DIR` (its own, absolute) |
| `.env.motoko` | Motoko / Coolify | `FLUFFMIND_ADMIN_EMAIL` (Coolify generates the password) |
| `.env.local` | Optional plaintext overrides loaded by Mise, no secrets | e.g. `FLUFFMIND_CORE_URL` |
| `.env.example` | Catalog of the variables (committed) | |

```sh
pnpm env:dev                    # serve with .env (add --vault ~/notes); UI: pnpm web:dev
pnpm env:dev:host               # serve with .env.host
pnpm env:motoko printenv FLUFFMIND_ADMIN_EMAIL    # run any command with .env.motoko

pnpm env:set FLUFFMIND_ADMIN_EMAIL you@example.com -f .env.motoko    # set one value
pnpm env:encrypt                # re-encrypt after editing plaintext values
```

`dotenvx encrypt` / `set` can prefer a variable already in your shell over the file's value:
unset any `FLUFFMIND_*` first.

Docker Compose reads `.env` by itself and would take an encrypted value literally (the
ciphertext would become the password). With an encrypted `.env`, run
`pnpm exec dotenvx run -f .env -- docker compose up --build`.

**Motoko:** Coolify does not read these files: copy the values into its environment UI
(`docker-compose.coolify.yml` maps `FLUFFMIND_ADMIN_EMAIL`).

---

## MCP (AI agents)

Fluffmind exposes vault tools over [Model Context Protocol](https://modelcontextprotocol.io):

| Tool | Description |
| ---- | ----------- |
| `get_workspace` | Confirm the bound vault + token scope |
| `search_notes` | Search by title or id |
| `read_note` | Read markdown + frontmatter |
| `write_note` | Create/update a note (write scope) |
| `create_note` | Create a note, never over an existing one, from a template too (write scope) |
| `patch_frontmatter` | Set or unset properties, body untouched (write scope) |
| `query_notes` | Notes by folder and frontmatter |
| `move_note` | Move or rename a note, links rewritten (write scope) |
| `list_versions` | A note's stored versions |
| `restore_version` | Restore one version (write scope) |
| `list_backlinks` | Incoming wikilinks |
| `get_graph` | Vault link graph |
| `create_task` | Append `- [ ]` task (write scope; default `inbox/tasks`) |

### Remote HTTP (agent tokens)

Create a token on the machine (team mode: add `--user <owner email>`), shown once:

```sh
fluffmind token create --vault default --scope write    # token list / token revoke <id>
```

Then point your client at `/api/mcp` with it:

```json
{
  "mcpServers": {
    "fluffmind": {
      "url": "https://your-host/api/mcp",
      "headers": { "Authorization": "Bearer fm_agent_…" }
    }
  }
}
```

The binary's own agent CLI uses the same token: `fluffmind agent login --server <origin> --vault
<id>` stores it, then `fluffmind note read|write|create|patch|query|search|move|history|restore` (or
`FLUFFMIND_URL` + `FLUFFMIND_TOKEN`); see `apps/docs/guide/agents.md`.

### Local (stdio)

```json
{
  "mcpServers": {
    "fluffmind": {
      "command": "fluffmind",
      "args": ["mcp", "--vault", "/absolute/path/to/your/vault"]
    }
  }
}
```

More detail: [`apps/docs/guide/mcp.md`](./apps/docs/guide/mcp.md).

---

## Releasing

A `v*` tag builds, smokes and publishes the five archives, the GHCR image and the GitHub
Release: [RELEASING.md](./RELEASING.md) (how to cut one, dry run, rollback). Changes per
version: [CHANGELOG.md](./CHANGELOG.md).

---

## Status & docs

The Rust core ([PRD-043](foam/prd/PRD-043-rust-core.md), [epic](./foam/board/epic-rust-core.md))
replaced the Node server, Postgres and the daemon sidecar. The screens of the UI redesign
([PRD-044](foam/prd/PRD-044-ui-redesign.md)) are in place; its final cleanup is still open.
`crates/fluffmind-daemon` (iroh mesh) is frozen.

| Doc | Purpose |
| --- | ------- |
| [`design-rationale.md`](./foam/product/design-rationale.md) | Why the architecture looks like this |
| [`DESIGN.md`](./DESIGN.md) | Design system for the UI (tokens, components, accessibility) |
| [`AGENTS.md`](./AGENTS.md) | Conventions and gotchas for humans & agents |
| [`foam/board/`](./foam/board/) | Current work |
| [Milestones](https://github.com/chatondearu/fluffmind/milestones) | P0 → P7 history |

## License

[MIT](./LICENSE).
