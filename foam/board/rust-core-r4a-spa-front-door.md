---
title: "feat(core): embedded SPA and Rust front door for solo instances"
status: in-review
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r2b-links-graph-search]
---

Slice R4a of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **L**). Epic: [[epic-rust-core]].

## Goal

Nuxt builds as an SPA embedded in the binary; `fluffmind serve --vault <dir>` runs the whole solo editing experience with no Node process (auth mode `none`).

## Acceptance

- [x] Nuxt `ssr: false` + `nuxi generate`; SSR-only code removed (`auth.global.ts` server branch, `useAuth` cookie forwarding); `/ws/vault` → `EventSource`; note HTML rendered in the browser.
- [ ] With no Node running: open, edit, create, rename, delete notes and folders; graph, backlinks, search and boards work. (API covered by `tests/front_door.rs`. Browser walk-through deferred: covered by the UI-0 parity suite app target once merged + owner smoke; commands in Notes.)
- [x] Unported `/api/*` is proxied to `FLUFFMIND_LEGACY_URL` when set, else 404.
- [x] `--host 0.0.0.0` in mode `none` exits with the S0 message unless `FLUFFMIND_ALLOW_OPEN=1`.
- [x] `pnpm typecheck` and the SPA build green (CI step "SPA build", PR #175).

## Notes

- PR: https://github.com/chatondearu/fluffmind/pull/175
- Owner smoke (no Node running), from the repo root:
  1. `pnpm install` then `pnpm --filter @fluffmind/web run generate` (writes `apps/web/.output/public`).
  2. `mise exec -- cargo run --release -p fluffmind-server -- serve --vault /path/to/a/copy/of/a/vault` (release embeds the SPA; a debug build reads the folder from disk).
  3. Open `http://127.0.0.1:8788`: open, edit, create, rename, delete notes and folders; graph page, backlinks under a note, sidebar search, a board note (`kanban-plugin` frontmatter). Check the files in the vault folder after each step.
  4. Optional: `FLUFFMIND_LEGACY_URL=http://127.0.0.1:3000` with the Node server on 3000 for Settings (unported routes).
- SPA: `ssr: false`. `nuxi generate` writes `apps/web/.output/public`; `rust-embed` embeds it in release builds (`allow_missing`: without a build the binary still serves the API and answers `/` with "The UI is not built…"); debug builds read the folder from disk. `spa.rs` serves files (`_nuxt/` immutable, others `no-cache`, plain relative paths only), `200.html` then `index.html` as the shell for every other `GET` outside `/api`, `/core/` and `/health`; a missing `_nuxt/` file is a 404, never HTML. The Node server keeps serving the same SPA shell (team instances until R5a); `00-sync-auth-runtime` still sets `authEnabled` per request there. The generated shell is built without `DATABASE_URL`, so it is solo (`authEnabled: false`). The open-instance guard and the vault bootstrap skip `import.meta.prerender` (generate prerenders the shell, no server listens).
- SSR-only code removed: the `import.meta.server` session fetch in `auth.global.ts`, the server origin and cookie forwarding in `useAuth.ts`, `nitro.experimental.websocket`, `/ws/vault` and `vault-ws-peers.ts`. Live updates: `GET /api/events` (SSE) on both stacks, one `vault-invalidate` JSON per message, scoped server-side to the active workspace (Node: session; Rust: the UI vault), so the client no longer filters by id. Node's note read drops `html` (`render.ts`, `wikilink-render.ts`, `remark-rehype`, `rehype-stringify`, `unified` removed): the page never used it, the editor renders the Markdown.
- Rust `/api/*` (`api.rs`), Node's request and answer shapes (`committed`/`pushed` always false), on the **first configured vault** (`--vault` = `default`; shortcut until the vault switcher of UI-3): `GET|POST /api/notes`, `GET|PUT|PATCH|DELETE /api/notes/{*id}` (`{ newId }` or `{ folder }`), `POST /api/folders`, `PATCH|DELETE /api/folders/{*path}` (`?recursive`), `GET /api/graph`, `GET /api/sync-status` (`{ snapshot }`), `POST /api/sync/snapshot`, `GET /api/events`. Search is the sidebar's client-side filter over `GET /api/notes`; boards use the note read and a body-only `PUT`.
- Saves: the UI sends the body and the frontmatter apart, so Rust now writes `serializeNoteFile` (`parser::serialize_note_file`): js-yaml block style, a scalar that would not read back as the same value is JSON-quoted (js-yaml single-quotes it; same values, different bytes), final line ending as gray-matter. Omitted frontmatter keeps the file's own; a body-only save on a note whose frontmatter does not parse is refused (400) rather than dropping it. `expectedContentHash` mismatch → 409; `POST` on an existing id → 409. Checked under the vault lock (`Vault::save_note`).
- Content roots (ADR-012) are now enforced on every Rust mutation (`Vault::writable`, 400 like Node's `ContentRootViolationError`), for `/api` and `/core/v1` alike.
- Guards: the gate is unchanged for `/api/*` and the SPA (loopback `Host` only without a token, JSON on every write, no CORS). `FLUFFMIND_ALLOW_OPEN=1` lets a non-loopback bind start and skips the `Host` check; JSON is still required. With `FLUFFMIND_CORE_TOKEN` (the core behind Node) every route except `/health` needs the bearer, UI included. UI calls with no body (`DELETE` note/folder, `POST /api/sync/pull`, `POST /api/sync/snapshot`) now send `body: {}`.
- Legacy proxy: `FLUFFMIND_LEGACY_URL` must be a plain `http://host:port` origin (checked at start). Unrouted `/api/*` requests, and wrong methods on ported paths (`POST /api/notes/publish`), are forwarded after the gate, hop-by-hop headers dropped, `Host` set from the target; unreachable → 502. Without it, 404 `{ error }`. Settings (`/api/deployment-info`, agents, sync mode) and auth routes are not ported: they work only through the legacy server.
- Also in this PR: `-c protocol.ext.allow=never` on every snapshot `git` call (R3 review), and the owner's validation of the UI prototype recorded on [[epic-ui-redesign]].
- Deferred: Node-side settings/agent routes in Rust (R4b/R6); vault choice in the UI (UI-3); events for files changed outside the API (as before).
