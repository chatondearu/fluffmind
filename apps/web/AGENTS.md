# Agent instructions — apps/web

See the root `AGENTS.md` first, the root `DESIGN.md` (design system) for any UI work,
and `foam/product/design-rationale.md` for the architecture rationale. This file covers
this app specifically.

## What this app is

The Nuxt **SPA source** of Fluffmind (`ssr: false`). `pnpm build` (`nuxt generate`) writes
`.output/public`, which the Rust binary (`crates/fluffmind-server`) embeds and serves with its
API. There is no `server/` directory and no Nitro runtime in production (PLAN-043 R8): never
add a server route here — an API is a route in the binary (`api.rs` and its siblings), with
a class in `server.rs::need` and a row in its route-table tests.

- `nuxi dev` proxies `/api` to `FLUFFMIND_CORE_URL` (default `http://127.0.0.1:8788`): run
  `cargo run -p fluffmind-server -- serve --vault <folder>` next to `pnpm run web:dev`.
- The binary serves its own sign-in, invitation and lock pages (`lock.html`); the SPA only
  runs once a request is allowed. Every write must be JSON (CSRF guard): a call without a
  body sends `body: {}`.
- API answer shapes live in `app/utils/vault-types.ts` (the former Node server's shapes, kept
  by the binary: `GET /api/notes`, `/api/notes/:id`, `/api/graph`).
- Live updates: `useVaultInvalidate` opens `EventSource('/api/events')`.
- Some screens still call routes the binary never had (e.g. GitHub, v1 workspaces); the
  settings, team and sign-in screens that replace them are cards UI-8 and UI-9.

## Conventions

- Import convention: **extensionless** relative imports (`./vault-tree`, not
  `./vault-tree.ts`) — this app's own generated tsconfig doesn't set
  `allowImportingTsExtensions` (unlike `packages/*`, see root `AGENTS.md`).
- Importing from `@fluffmind/design-system`: use the plain package entry
  (`@fluffmind/design-system`) for tokens/the Uno preset, and the
  `@fluffmind/design-system/src/components` subpath specifically for Vue components.
  Don't import both from the same barrel — see that package's `AGENTS.md` for why.
- Pages: standard Nuxt file-based routing under `app/pages/**/*.vue`. Catch-all routes (note
  ids contain slashes) use the `[...param]` naming, e.g. `app/pages/v/[vault]/n/[...slug].vue`.
- `pages/dev/*` (the components demo) exists in `nuxi dev` only, never in a build.
