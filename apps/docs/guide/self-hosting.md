# Self-hosting

A server runs the same `fluffmind` binary in one container, from the repository's
`Dockerfile` (SPA build → static Rust binary → small Alpine image with `git`). Each release
publishes it as `ghcr.io/chatondearu/fluffmind:<version>`, `linux/amd64` only. A stable
release is also tagged `:latest`; a release candidate has its version tag only. `:beta` is no
longer updated: it stays on `2.0.0-beta.9`.

## Coolify (3 steps)

1. Create the resource: a **Docker Compose Empty** resource with the content of
   `docker-compose.coolify-image.yml` (the published image; set `FLUFFMIND_IMAGE_TAG` to an
   exact version such as `2.0.0-rc.1`, as its default `beta` is the older `2.0.0-beta.9`), or a
   **Docker Compose** resource on the repository with `docker-compose.coolify.yml` (built from
   source).
2. Set `FLUFFMIND_ADMIN_EMAIL`: the first admin. Coolify generates the password
   (`SERVICE_PASSWORD_ADMIN`, shown in the environment UI) and a domain on port 8788.
3. Deploy, open the domain and sign in: vault `notes` (`/vaults/notes`) is ready.

Optional: more vaults. As an admin, open the vault switcher → **Add vault…** and pick a
folder under `/vaults`; **Settings → Vault** edits it and **Settings → Team** grants access.
From a script, with the admin API, signed in:

```sh
curl -c jar -H 'content-type: application/json' \
  -d '{"email":"you@example.com","password":"<password>"}' https://<domain>/login
curl -b jar -X PUT -H 'content-type: application/json' \
  -d '{"path":"/vaults/work","git":"commit","gitInit":true}' https://<domain>/api/admin/vaults/work
```

The first start writes `[auth] mode = "users"`, creates the admin and, since no vault was
ever configured, vault `notes` at `FLUFFMIND_DEFAULT_VAULT`; later starts ignore these
variables. Admins invite people by link (`POST /api/admin/invitations`), make teams and
grant `read`, `write` or `owner` per vault.

## Volumes

| Mount | Holds |
| ----- | ----- |
| `/data` | `fluffmind.toml` (vault entries, auth mode), `fluffmind.db` (accounts, sessions, tokens), `history.db` (earlier versions of notes, Recently deleted) |
| `/vaults` | the notes; a vault may not sit inside the data dir |

Back up both. Notes are plain files: `/vaults` alone is enough to recover them, but not their
history or Recently deleted, which are only in `/data`.

## Variables

| Variable | Notes |
| -------- | ----- |
| `FLUFFMIND_ADMIN_PASSWORD` | First start only, 8+ characters. Alone: a solo password lock. |
| `FLUFFMIND_ADMIN_EMAIL` | With the password: team mode, this account is the first admin. |
| `FLUFFMIND_DATA_DIR` | `/data` in the image. |
| `FLUFFMIND_DEFAULT_VAULT` | Folder of vault `notes`, created on a first start with no vault ever configured; unset: `/vaults/notes` (a warning and no vault if `/vaults` is not writable). Empty: none. A folder set here that cannot be used stops the start. |
| `FLUFFMIND_CORE_TOKEN` | Optional bearer for scripts (`/core/v1`). |
| `FLUFFMIND_ALLOW_OPEN` | `1` lets an instance with no lock listen publicly. Avoid. |
| `FLUFFMIND_NO_OPEN` | Set in the image. Outside a container, set `FLUFFMIND_NO_OPEN=1` for a binary behind a reverse proxy on `127.0.0.1`: otherwise it counts as a desktop, and turning a vault's agent access on writes a token to the service user's `credentials.toml`. |

Without a lock (password, accounts or `[forward_auth]`) the container refuses to listen on
its public address and exits with the reason.

## Behind an SSO proxy

Add to `/data/fluffmind.toml`:

```toml
[forward_auth]
header = "Remote-Email"              # the proxy's identity header
trusted_proxies = ["172.16.0.0/12"]  # the proxy's addresses; never 0.0.0.0/0
auto_create = false                  # team mode: make an account for an unknown email
```

The header is believed only from those addresses and stripped from every other request.

## Git snapshots

A vault entry may set `git = "commit"` (local commits) or `"sync"` (commit, then fetch,
replay your commits on the new ones and push to `origin`; bringing in remote commits needs Git 2.40
or later). A save writes the file only: your changes are committed after 5
minutes without edits (every 30 seconds of pause once you have been writing for an hour), when
the server stops, or on **Snapshot now**. The binary never creates a nested repository; `gitInit` allows
`git init` of a folder that is in no repository. A `sync` remote needs a credential for the
container user (`fluffmind`, uid 1001): a deploy key or a credential helper.

Each author's changes are committed apart. Settings → Account → **Commit identity** sets the name
and email on your commits, for example your GitHub `…@users.noreply.github.com` address. Without
one, the solo owner's commits use the repository's own `user.name` / `user.email` if set; else
FluffMind makes a stable pseudonym. Your account email is never used. The identity belongs to this
server: a remote server has its own.

## A vault from a GitHub repository

Admins add one from the app: vault menu → **Add vault…** → **Git remote**.

1. Paste the repository URL: `git@github.com:owner/repo.git` (private) or
   `https://github.com/owner/repo` (public: no key, commits stay local). Only `github.com`.
2. Private: **Create deploy key**, then add the key on GitHub (repository → Settings → Deploy
   keys), with "Allow write access" if snapshots should push. Fluffmind made this key for the
   vault alone; its private half stays in `/data/keys/<vault>/id_ed25519` (0600) and is never shown.
3. **Load branches**, pick one (the default is preselected), choose the updates, open the vault.

The server clones the branch into a new folder under `/vaults` (full history, at most 2 GiB
and 10 minutes; a repository whose `.gitattributes` declares a filter driver, such as Git LFS,
is refused). Every later fetch is capped the same way, and a branch whose files would take
more than 2 GiB or 200 000 files once checked out is refused before anything is written.
**Check now** and **Apply** run at most once per 10 seconds; periodic checks that keep failing
wait longer each time (up to 6 hours). SSH runs with that key only and trusts GitHub's host keys built into the binary,
never one learned on first use.

| Setting (`fluffmind.toml`) | Values |
| -------------------------- | ------ |
| `remote`, `branch` | the repository and its branch (both: a GitHub vault) |
| `update` | `auto` (default): fetch, replay local snapshots on new commits, `diverged` on a conflict; `notify`: fetch only, the app shows "New version available" with **Apply** |
| `update_interval` | minutes between fetches (5) |

Snapshots are `sync` over SSH. If GitHub refuses a push (a key without write access), the
vault falls back to local commits and Settings → Vault → Synchronisation says so; **Check now**
tries again. The same tab also shows the last fetch and rotates or deletes the key (a rotation shows
the old key to remove from GitHub).

## Docker Compose

```sh
cp .env.example .env        # set FLUFFMIND_ADMIN_PASSWORD (and FLUFFMIND_ADMIN_EMAIL)
docker compose up --build   # http://127.0.0.1:8788, loopback only
```

Health check: `GET /health` (no auth), used by the image's `HEALTHCHECK`.

## From v1

See the README § From v1: `fluffmind migrate-from-v1 --dump v1.sql --dry-run`, read the
report, then run it without `--dry-run`. A Coolify resource that ran v1 follows README
§ VPS / Coolify from v1: auto-deploy off, `pg_dump` before switching (the new compose has no
Postgres), `docker-compose.coolify-from-v1.yml` to mount the old note volumes under
`/vaults`, migrate, and how to roll back.
