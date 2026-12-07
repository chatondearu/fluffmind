# Self-hosting

Use `docker-compose.coolify.yml` as a Coolify **Docker Compose** resource.
`DATABASE_URL` is wired automatically to the Compose Postgres service, so you normally
only set the variables below in Coolify’s Environment UI.

## Auth is on by default

A Coolify instance has a public domain. With auth off, anyone who finds it can read and
write the vault, so `AUTH_DISABLED` defaults to `false`. With auth off, the server refuses
to start on a non-loopback host or a public URL, and logs how to enable auth.
`FLUFFMIND_ALLOW_OPEN=1` overrides that check; set it only when something else (a VPN, an
auth proxy) already guards the domain. For a single-user setup without auth, run the
portable package on your own machine instead.

## Better Auth variables

| Variable | Required | Notes |
| -------- | -------- | ----- |
| `AUTH_DISABLED` | default `false` | Keep `false` on a public domain |
| `BETTER_AUTH_SECRET` | yes | ≥ 32 random bytes (`openssl rand -base64 32`) |
| `BETTER_AUTH_URL` | yes | Public URL, for example `https://fluffmind.example.com` (no trailing slash) |
| `GITHUB_CLIENT_ID` / `GITHUB_CLIENT_SECRET` | for GitHub login | GitHub **OAuth App** (identity) |
| `GITHUB_SYNC_TOKEN_SECRET` | recommended | Encrypts workspace PAT links at rest |

Set the GitHub OAuth App callback URL to:

```text
{BETTER_AUTH_URL}/api/auth/callback/github
```

The first signup on an empty instance becomes an admin and can create the first
workspace. Admins manage any workspace from `/settings/admin` (and
`/settings/admin/workspaces/[id]`) without joining it — members, GitHub sync,
tokens, and danger-zone ops — per ADR-015.

## GitHub App (optional)

For multi-workspace and multi-repository autonomy without pasting personal access
tokens, configure a GitHub App. Follow the dedicated
[GitHub App setup](./github-app-setup) guide.

## Webhooks, schema, and health checks

Point GitHub webhooks at:

```text
POST {BETTER_AUTH_URL}/api/webhooks/github
```

Subscribe to push and installation events when using a GitHub App.

After deployment, run Drizzle migrations against Postgres whenever new SQL migrations
land under `packages/db/drizzle/` (for example, `0001_*` for GitHub App link columns).

Use `GET /api/health` as the health check endpoint; it is also used by the Docker
health check.

## Sync daemon and relay

The Compose file runs a `sync` service next to `web`: the Rust `fluffmind-daemon`, built from
the Dockerfile `daemon` target. It shares the `vault-data` and `workspaces-data` volumes and
keeps its node key in `sync-data` (the peer identity — keep that volume). It has no public
domain: `web` reaches it at `http://sync:8787` with a bearer token that Coolify generates.
Workspaces in `git-live` mode ignore it.

To sync peers on different networks, self-host an `iroh-relay`: set `COMPOSE_PROFILES=relay`
so the optional `relay` service starts, give it the domain Coolify generates for port 3340
(the proxy terminates TLS), then set `FLUFFMIND_RELAY_URL` to that `https://` URL.
The relay accepts any iroh endpoint by default (traffic stays end-to-end encrypted, but anyone
can use its bandwidth); to restrict it, list your devices' endpoint ids (`endpointId` in each
daemon's `GET /v1/mesh`) under `access.allowlist` in `deploy/iroh-relay.toml`.
