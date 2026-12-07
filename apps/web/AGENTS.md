# Agent instructions — apps/web

See the root `AGENTS.md` first, the root `DESIGN.md` (design system) for any UI work,
and `foam/product/design-rationale.md` for the architecture rationale. This file covers
this app specifically.

## Vault engine (`server/vault/`)

- `parser.ts` — markdown + frontmatter parsing (gray-matter + remark). Produces one
  mdast AST, reused for both indexing and rendering — don't add a second, independent
  markdown→HTML renderer.
- `wikilinks.ts` — extracts raw `[[target]]` / `[[target|alias]]` text. Does not
  resolve targets (that needs the full note index).
- `index.ts` — `buildVaultIndex(vaultPath)`: walks the vault, builds notes/links/
  backlinks/graph. **A file that fails to parse is skipped with a `console.warn`, not
  fatal** — this was a real bug found against a real vault (one malformed frontmatter
  block used to 500 the entire `/api/notes` response). Keep it that way; one bad file
  must never take down the whole vault.
- `reader.ts` — reads a single note fresh from disk by id. No caching of full content
  across requests.
- `render.ts` — generic AST → HTML (remark-rehype + rehype-stringify). Deliberately
  has no idea what a wikilink is.
- `wikilink-render.ts` — turns `[[...]]` into real `<a>` links (or a styled dead link
  if unresolved), using the index's already-resolved link data. Called right before
  `render.ts`, not merged into it — keeps the generic renderer generic.
- `service.ts` — `getVaultIndex()` memoizes the index; awaits `bootstrapWorkspace()`
  first so a fresh clone happens before the index is built. In dev, a chokidar watcher
  invalidates the cache on file changes. `invalidateVaultIndex()` drops the cache —
  called by `write.ts` after a commit.
- `sync.ts` — `bootstrapWorkspace()` (clone/init/fetch + sync warnings at boot) and
  `getWorkspaceSyncStatus()` for `GET /api/sync-status`.
- `workspace.ts` — resolves `WorkspaceConfig` (path, remote, branch, `contentRoots`,
  `syncMode`). Auth-off / `VAULT_PATH` always uses `contentRoots: []` (full tree).
  `syncMode` defaults to `git-live`; solo override via `SYNC_MODE` (PRD-042).
- `sync-mode.ts` — parse `git-live` | `mesh-live` (ADR-016…018).
- `writer-prefix.ts` — mesh-live path ownership: `writers/<kind>/<id>/` from
  `device|agent|user:<id>` (ADR-017).
- `publish.ts` — explicit draft → canonical publish (`POST /api/notes/publish`).
- `hosted-writer.ts` / `mesh-write.ts` — session → `user:<id>`, agent →
  `agent:<tokenId>`, solo → `device:solo` (`SYNC_WRITER_DEVICE`); mesh-live short
  ids rewritten under the writer prefix.
- `vault-invalidate.ts` + `/ws/vault` — fan-out after note write/publish; client
  composable `useVaultInvalidate` (nitro `experimental.websocket`).
- `mesh-apply.ts` / `mesh-peer-bootstrap.ts` — bind a `MeshSyncTransport` per workspace.
  Opt-in via `FLUFFMIND_DAEMON_URL`: one `DaemonMeshTransport` (HTTP only; Nuxt never
  links iroh, ADR-020) per mesh-live workspace. Boot (auth-off `default`, auth-on every
  mesh-live workspace) and every `syncMode` / `contentRoots` change push the vault with
  `PUT /v1/vaults/:id` (a non-mesh-live push detaches it). Mesh-live writes, publish,
  note delete/rename and folder delete/rename call `POST /v1/mesh/changed` (`deleted`
  tombstones; canonical paths carry `published: true`). Remote changes arrive on the SSE
  stream as `persisted` updates: `applyMeshFileUpdate` only invalidates (the daemon
  already wrote the file). `atomic-write.ts`: Nuxt writes vault files via temp + rename.
- `content-roots.ts` — normalizes root paths and guards index/mutations; empty `[]` =
  whole repo. See ADR-012.
- `server/utils/admin-workspaces.ts` — instance-admin workspace inventory and dangerous
  ops (reset-hard, invalidate index, force unlink, delete, rebind orphan). Routes under
  `/api/admin/workspaces/*`; gated by `requireAdminInstance` (`server/utils/admin.ts`).
  Destructive actions require name confirmation via `ConfirmActionDialog`; paths must
  stay within `WORKSPACES_ROOT`. See ADR-013.
- `server/utils/workspace-manage-authority.ts` — `requireWorkspaceManageAuthority` lets
  instance admins manage any workspace (members, GitHub, tokens, content roots) without
  membership; owners only their own. Admin writes go to `admin_audit`. Console:
  `/settings/admin/workspaces/[id]`. See ADR-015.
- `server/utils/admin-github.ts` — instance-admin GitHub App status and installation
  recovery (list, resync, unlink-all workspaces, remove from DB). Routes under
  `/api/admin/github/*`; gated by `requireAdminInstance`. Destructive actions require
  typing `installationId`; local DB only — never uninstalls the App on GitHub. See ADR-014.
- Collaborator sync (`packages/integrations` `syncWorkspaceMembersFromGitHub`, wired via
  `server/utils/github-sync.ts` + hourly cron) must **never** remove the last owner or
  leave an org with zero members (`skippedProtected`). Abort the whole deletion sweep when
  GitHub returns an empty collaborator list or zero Fluffmind users resolve
  (`deletionSweepSkipped`). Do not tag workspace creators as `source=github` — pin them
  `source=manual` via `pinWorkspaceCreatorAsManual` on create/onboarding. Resolve GitHub
  users by numeric `accountId` **and** login (`server/utils/github-identity.ts`).
- `write.ts` — `writeToWorkspace(workspaceId, id, content)`: delegates to `lock.ts`,
  then updates/creates notes via Git (`note-id.ts` validates ids on create).
  Git plumbing itself (`ensureWorkingCopy`/`commitAndPush`) lives in
  `@fluffmind/integrations`, not here.
- `lock.ts` — `withWorkspaceLock` / `withWorkspaceWriteLock` (P7a, ADR-007): local
  promise chain + Postgres session advisory lock when `DATABASE_URL` is set, else
  cross-process file lock via `proper-lockfile` under `WORKSPACES_ROOT/.fluffmind-locks/`
  (outside each workspace git dir). `LOCK_WAIT_MS` (default 45000) →
  `WorkspaceLockTimeoutError` → HTTP 503 on mutation routes. Calls
  `assertVaultWritable()` first when `VAULT_READONLY=true`.
- `readonly.ts` — `VAULT_READONLY=true` gate (`assertVaultWritable` / `VaultReadOnlyError`).

## Config

- `VAULT_PATH` (required) — absolute path to a folder of markdown notes. Also the
  server's Git working copy when auth is disabled (P1 mode). When writable (default),
  needs a writeable mount (no `:ro`). With `VAULT_READONLY=true`, mutations are
  rejected even if the filesystem is writable.
- `VAULT_READONLY` (optional) — when exactly `true`, all vault mutations fail with
  HTTP 403 (portable: `--readonly`). UI may still look editable; server enforces.
- `AUTH_DISABLED` (optional) — when `true`, force legacy P1 behavior (no auth, single
  workspace).
- `WORKSPACES_ROOT` (optional, default `/data/workspaces`) — root dir for per-org
  workspaces when auth is enabled.
- `BETTER_AUTH_SECRET` / `BETTER_AUTH_URL` — required when auth is enabled.
- `GITHUB_CLIENT_ID` / `GITHUB_CLIENT_SECRET` — required for GitHub OAuth login when
  auth is enabled. Callback: `{BETTER_AUTH_URL}/api/auth/callback/github`.
- `GITHUB_SYNC_TOKEN_SECRET` — recommended when auth is on; encrypts workspace PAT
  tokens at rest (`github-token-crypto.ts`).
- `GITHUB_APP_ID` / `GITHUB_APP_PRIVATE_KEY` — optional; when both set, enables GitHub
  App install flow and installation-token git/sync for workspaces in `authMode=app`.
  App permissions: Contents R/W, Metadata R, Administration R/W (create repos on
  workspace create), Members/collaborators R. Re-approve the install after adding
  Administration. PEM key supports `\n` escapes in `.env`.
- `GITHUB_APP_SLUG` — optional; required for `GET /api/github/app/install-url` (install
  button in settings).
- `GITHUB_APP_WEBHOOK_SECRET` — optional; preferred webhook HMAC secret for
  `POST /api/webhooks/github` (installation + push events). Falls back to
  `GITHUB_WEBHOOK_SECRET`.
- `POST /api/workspaces/adopt` lets an owner (or `workspace:manage`) copy legacy `VAULT_PATH` contents into the active workspace vault when it is still empty (or only has `.git`).
- `GIT_REMOTE_URL` (optional) — if unset, writes still commit locally, just never
  pushed. If set, `writeToWorkspace` pushes and rebases automatically on a rejected push.
- `GIT_BRANCH` (optional, default `main`).
- `VAULT_GIT_INIT` (optional) — `ensureWorkingCopy` `git init`s an empty vault folder
  automatically, but a **non-empty** folder that is not a repo only when this is exactly
  `1`; otherwise Git is skipped (files saved, no commit). A folder inside another work
  tree, or a failed work-tree probe, always skips Git (PLAN-043 R0). So workspace
  creation must leave the vault empty: `bootstrapWorkspace` seeds `welcome.md` after init.
- `SYNC_MODE` (optional, default `git-live`) — auth-off live path: `git-live` commits
  via Git; `mesh-live` writes files only (no live commit/push). Per-workspace column
  `workspace_config.sync_mode` when auth is on.
- `FLUFFMIND_DAEMON_URL` (optional) — server-side daemon base URL for the mesh peer
  (see `mesh-peer-bootstrap.ts`); with `FLUFFMIND_DAEMON_TOKEN` as bearer. Unset = no
  mesh peer. `FLUFFMIND_RELAY_URL` / `FLUFFMIND_MESH_DIRECT` are daemon-side only.
- `FLUFFMIND_CORE_URL` (optional, PLAN-043 R1) — Rust core base URL (`fluffmind serve`).
  When set, note and folder mutations are written by the core (`server/vault/core.ts`)
  and **no Git call runs on save**, whatever the sync mode. Since R2b, `GET /api/graph`,
  the backlinks of `GET /api/notes/:id` and the MCP/agent `search_notes`,
  `list_backlinks`, `get_graph` read from the core too (`server/mcp/handlers.ts`); the
  note body, HTML and links still come from Nuxt's index. The workspace id is the
  core's vault id (auth-off `default` = `fluffmind serve --vault "$VAULT_PATH"`), and the
  core must serve the same folder Nuxt reads. `FLUFFMIND_CORE_TOKEN` is sent as the
  bearer (server-side only). Unset = unchanged behavior. Core saves are committed only by
  the core's own Git snapshot (PLAN-043 R3: per vault `git = off | commit | sync`, `off`
  by default); until one runs, a Git pull (webhook, "Sync now") on that vault is refused
  by Git (409, files untouched); `pullFromRemote` passes `--no-autostash` so a
  `rebase.autoStash` config cannot stash them. With the core, `GET /api/sync-status`
  returns `{ snapshot: { mode, status, message? } }` and `POST /api/sync/snapshot`
  ("Snapshot now", `note:write`) forwards to the core; `SyncStatusBar` shows that status.
- `NUXT_PUBLIC_DAEMON_URL` (optional) — portable mode: when set (e.g.
  `http://127.0.0.1:8787`), note autosave uses `useDaemonNotes` → Nitro
  `/__daemon` proxy → daemon `PUT /v1/notes` (no Nuxt Git vault write API).
  Leave unset for hosted / AUTH_DISABLED Nuxt vault saves. The proxy is a Nitro route
  rule (`daemon-proxy.ts`) registered at build / dev start **only** when this URL is set
  **and** auth is off; hosted (auth on) has no `/__daemon` and reaches the daemon
  server-side only. The proxy never adds `FLUFFMIND_DAEMON_TOKEN`.
- Import convention: **extensionless** relative imports (`./parser`, not
  `./parser.ts`) — this app's own generated tsconfig doesn't set
  `allowImportingTsExtensions` (unlike `packages/*`, see root `AGENTS.md`).
- Importing from `@fluffmind/design-system`: use the plain package entry
  (`@fluffmind/design-system`) for tokens/the Uno preset, and the
  `@fluffmind/design-system/src/components` subpath specifically for Vue components.
  Don't import both from the same barrel — see that package's `AGENTS.md` for why.

## Portable daemon smoke (UI↔daemon)

No easy Playwright path yet. Operator check:

The daemon is the Rust crate `crates/fluffmind-daemon` (ADR-020).

```sh
mise exec -- cargo run -p fluffmind-daemon -- --self-check
# Real vault, daemon on 8787, then the same contract over a real socket:
mise exec -- cargo run -p fluffmind-daemon -- --vault "$VAULT_PATH" &
node ../../scripts/daemon-contract-smoke.mjs http://127.0.0.1:8787 --vault "$VAULT_PATH"
curl -sS -X PUT http://127.0.0.1:8787/v1/notes \
  -H 'content-type: application/json' \
  -d '{"id":"smoke-ui","content":"ok\\n"}'
# UI: set NUXT_PUBLIC_DAEMON_URL=http://127.0.0.1:8787, restart Nuxt, edit a note —
# Network tab should show PUT /__daemon/v1/notes (not /api/notes).
```

## Adding a page or API route

Standard Nuxt file-based routing: `app/pages/**/*.vue`, `server/api/**/*.ts`. Catch-all
routes (note ids contain slashes) use the `[...param]` naming, e.g.
`server/api/notes/[...id].get.ts` / `app/pages/notes/[...slug].vue`.

- **Prefer reading the body off `event.node.req` on write routes** (see
  `server/api/notes/[...id].put.ts`). A root `pnpm.overrides` pins `h3` to Nitro's
  1.x (fixing the duplicate 2.x-rc from `@nuxt/eslint`'s config-inspector that used to
  break the auto-imported `readBody` — see root `pnpm-workspace.yaml` `overrides`), but the manual stream read is kept as defense
  in depth — it bypasses any future `h3` dedup drift and works regardless of which
  copy Nitro's auto-import resolves to.
- **`createError`'s `statusMessage` becomes the raw HTTP reason phrase** — a
  restricted charset that silently mangles non-ASCII characters (e.g. an em dash).
  Keep `statusMessage` short and ASCII-only; put real detail in `message`, which
  flows into the JSON error body untouched.
