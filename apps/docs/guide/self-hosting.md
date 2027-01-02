# Self-hosting

A server runs the `fluffmind` binary in one container (built by the repository's `Dockerfile`, or
`ghcr.io/chatondearu/fluffmind:<version>`, `linux/amd64` only; build from source on ARM). Stable
releases are also tagged `:latest`. `:beta` is no longer updated (stays on `2.0.0-beta.9`).

## Coolify (3 steps)

1. Create a **Docker Compose Empty** resource with the content of
   `docker-compose.coolify-image.yml` and set `FLUFFMIND_IMAGE_TAG` to an exact version such as
   `2.0.0-rc.4` (required: there is no default until there is a stable release; without it the
   deploy fails), or a **Docker Compose** resource on the repository with
   `docker-compose.coolify.yml`.
2. Set `FLUFFMIND_ADMIN_EMAIL` (the first admin). Coolify generates the password
   (`SERVICE_PASSWORD_ADMIN`) and a domain on port 8788.
3. Deploy, open the domain and sign in: vault `notes` (`/vaults/notes`) is ready.

**More vaults** (admins): vault menu → **Add vault…** with a folder under `/vaults`;
**Settings → Vault** edits it, **Settings → Team** grants access. Or by API:

```sh
curl -c jar -H 'content-type: application/json' \
  -d '{"email":"you@example.com","password":"<password>"}' https://<domain>/login
curl -b jar -X PUT -H 'content-type: application/json' \
  -d '{"path":"/vaults/work","git":"commit","gitInit":true}' https://<domain>/api/admin/vaults/work
```

The first start writes `[auth] mode = "users"` and creates the admin and vault; later starts
ignore those variables. Admins invite people by link and grant `read`, `write` or `owner` per
vault.

## Docker Compose

```sh
cp .env.example .env        # set FLUFFMIND_ADMIN_PASSWORD (and FLUFFMIND_ADMIN_EMAIL)
docker compose up --build   # http://127.0.0.1:8788, loopback only
```

With the password alone you get a solo password lock; with the email too, team mode. Health
check: `GET /health` (no auth).

## Volumes

| Mount | Holds |
| ----- | ----- |
| `/data` | `fluffmind.toml` (vaults, auth mode), `fluffmind.db` (accounts, sessions, tokens), `history.db` (earlier versions, Recently deleted) |
| `/vaults` | the notes; a vault may not sit inside the data dir |

**Back up both.** `/vaults` alone recovers the notes, not their history or Recently deleted.

## Variables

| Variable | Notes |
| -------- | ----- |
| `FLUFFMIND_ADMIN_PASSWORD` | First start only, 8+ characters. |
| `FLUFFMIND_ADMIN_EMAIL` | With the password: team mode, first admin. |
| `FLUFFMIND_DATA_DIR` | `/data` in the image. |
| `FLUFFMIND_DEFAULT_VAULT` | Folder of vault `notes`, created on a first start with no vault ever configured. Unset: `/vaults/notes` (a warning and no vault if `/vaults` is not writable). Empty: none. A folder set here that cannot be used stops the start. |
| `FLUFFMIND_CORE_TOKEN` | Optional bearer for scripts (`/core/v1`). |
| `FLUFFMIND_ALLOW_OPEN` | `1` lets an instance with no lock listen publicly. Avoid. |
| `FLUFFMIND_NO_OPEN` | Set in the image. Set it to `1` for a binary behind a reverse proxy on `127.0.0.1` too: otherwise it counts as a desktop, and turning agent access on writes a token to the service user's `credentials.toml`. |

Without a lock (password, accounts or `[forward_auth]`) the container refuses to listen on its
public address and says why. Serve it over **HTTPS**.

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

A vault entry may set `git = "commit"` (local) or `"sync"` (commit, fetch, replay your commits
and push to `origin`; needs Git 2.40+ to bring in remote commits). Changes are committed after 5
minutes without edits (30 seconds of pause after an hour of writing), at shutdown, or on
**Snapshot now**. `gitInit` allows `git init` of a folder in no repository; nested repositories
are never created. A `sync` remote needs a credential (deploy key or helper) for the container
user `fluffmind`, uid 1001.

Each author's changes are committed apart. Set your name and email in Settings → Account →
**Commit identity** (e.g. your `…@users.noreply.github.com` address); without it, a solo owner
uses the repository's `user.name` / `user.email` if set, else a stable pseudonym. Your account
email is never used. A remote server has its own identity.

## A vault from a GitHub repository

Admins: vault menu → **Add vault…** → **Git remote** (`github.com` only).

1. Paste `git@github.com:owner/repo.git` (private) or `https://github.com/owner/repo` (public:
   no key, commits stay local).
2. Private: **Create deploy key** and add it on GitHub (repository → Settings → Deploy keys) with
   "Allow write access" if snapshots should push. The key is for this vault alone; its private
   half stays in `/data/keys/<vault>/id_ed25519` (0600) and is never shown.
3. **Load branches**, pick one, choose updates, open the vault.

The server clones into a new folder under `/vaults` (full history, at most 2 GiB and 10 minutes).
Repositories using a filter driver such as Git LFS are refused, as is a branch whose files would
exceed 2 GiB or 200 000 files. SSH uses that key only and trusts GitHub's host keys built into
the binary. **Check now** and **Apply** run at most once per 10 seconds; failing checks back off
up to 6 hours.

| `fluffmind.toml` | Values |
| ---------------- | ------ |
| `remote`, `branch` | the repository and branch |
| `update` | `auto` (default): fetch and replay your snapshots on new commits, `diverged` on a conflict; `notify`: show "New version available" with **Apply** |
| `update_interval` | minutes between fetches (5) |

If GitHub refuses a push, the vault keeps committing locally and Settings → Vault →
Synchronisation says so; **Check now** retries. That tab also shows the last fetch and rotates or
deletes the key (after a rotation, remove the old key from GitHub).

## From v1

v1 (Node + Postgres) is moved in once by `fluffmind migrate-from-v1`, from a `pg_dump
--data-only` file, with `VAULT_PATH` / `WORKSPACES_ROOT` set as in v1:

```sh
fluffmind migrate-from-v1 --dump v1.sql --url https://<new-url> --dry-run   # read the report
fluffmind migrate-from-v1 --dump v1.sql --url https://<new-url>
```

It writes vault entries, accounts (each with a single-use set-password link), one team per
organization and the grants, flattens mesh drafts and **never deletes a file**. Existing
accounts, vaults and grants are kept.

### Coolify from v1

The new compose has one service, **no Postgres**, and does not mount the v1 volumes (`/data` is
now the data dir, so a vault left in `/data/vault` would be refused). In order:

1. **Before the new version lands**, turn auto-deploy **off** and note the commit now deployed:
   that is your rollback.
2. **Dump the database** while Postgres still runs:

   ```sh
   docker ps --format '{{.Names}}' | grep postgres
   docker exec <postgres container> sh -c 'pg_dump -U "$POSTGRES_USER" --data-only "$POSTGRES_DB"' > v1.sql
   ```

   Optionally copy each volume (`docker volume ls | grep -E 'vault-data|workspaces-data|postgres-data'`):
   `docker run --rm -v <volume>:/v -v "$PWD":/b alpine tar czf /b/<volume>.tgz -C /v .`
3. **Switch** the resource's compose file to `docker-compose.coolify-from-v1.yml` (it mounts
   `vault-data` at `/vaults/vault` and `workspaces-data` at `/vaults/workspaces`, reusing the
   volumes). Set `FLUFFMIND_ADMIN_EMAIL` to your v1 email (the migration keeps that account, with
   the generated password, and adds its teams and grants), then deploy.
4. **Migrate**, dry run first, then restart (add `--sync-mode` only if v1 set `SYNC_MODE`):

   ```sh
   docker exec -i <fluffmind container> sh -c 'cat > /data/v1.sql' < v1.sql
   docker exec <fluffmind container> fluffmind migrate-from-v1 --dump /data/v1.sql \
     --vault-path /vaults/vault --workspaces-root /vaults/workspaces \
     --url https://<your-domain> --dry-run     # read the whole report
   docker exec <fluffmind container> fluffmind migrate-from-v1 --dump /data/v1.sql \
     --vault-path /vaults/vault --workspaces-root /vaults/workspaces \
     --url https://<your-domain>               # prints one set-password link per account
   docker restart <fluffmind container>
   ```

   Send each person their link (a lost one: `fluffmind password-link --user <email>`). Agent
   tokens are not migrated: re-issue them with `fluffmind token create`.
5. **Clean up later.** Delete `postgres-data` and `sync-data` only once you are sure, and turn
   auto-deploy back on.

**Rollback.** The migration never touches Postgres or its volume; in the note volumes it only
moves mesh drafts out of `writers/` (listed in the report). Set the compose file back to
`docker-compose.coolify.yml` at the commit from step 1: v1 mounts the same volumes and sees notes
saved since, but not accounts or grants created in the new version.
