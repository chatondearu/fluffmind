# PLAN-051 — Vault HTML pages: viewer, edit, public link, bridge

- **Status**: draft
- **PRD**: [[../prd/PRD-051-html-pages-and-sharing|PRD-051]] (approved 2026-12-14, H15b 2026-12-15)
- **ADR**: [[../decisions/ADR-033-html-pages-sandbox|ADR-033]] (accepted 2026-12-17)
- **GitHub**: one issue per card (board: [[../board/epic-html-pages|epic-html-pages]])
- **Date**: 2026-12-17

## Summary

A vault `.html` / `.htm` file is its own tree entry and runs in an app-origin iframe sandboxed
without `allow-same-origin`, with the same sandbox in the response CSP (viewer). A writer then edits
it in a CodeMirror HTML mode (edit). An owner publishes one file with a revocable read-only link
whose page runs at a single-use view id, never at the token (share). Later a `postMessage` bridge
hands a page data the user granted, and a key-value store with a quota (bridge, storage).

## Constraints (from ADRs)

| ADR | Constraint |
| --- | ---------- |
| [[../decisions/ADR-033-html-pages-sandbox|ADR-033]] | The whole contract: sandbox `allow-scripts allow-forms allow-downloads` on the iframe and in the CSP, never `allow-same-origin`; the exact CSP header; 25 MiB counted before the body; not an attachment (no `.html` in the allowlist, no `attachments::CSP`); always on; public link and bridge rules. |
| [[../decisions/ADR-021-rust-core-single-binary|ADR-021]] | One binary, one port. No second origin. |
| [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]] | A remote vault's file goes through `remote::proxy`; the local process sets the headers. Owner-only and link routes are not relayed. |
| [[../decisions/ADR-026-vault-attachments|ADR-026]] | Containment of the open path (`O_NOFOLLOW`, no symlink, no dot segment, content roots) is reused; the attachment route and its sniffer do not grow HTML. |
| [[../decisions/ADR-027-native-desktop-window|ADR-027]] | `desktop::route` unchanged; the frame is the app origin, so it loads in the window. |
| [[../decisions/ADR-030-codemirror-markdown-source-view|ADR-030]] | CodeMirror imports are limited to `SourceEditor.vue` and `utils/source-view/` by ESLint; the edit card amends this ADR in its PR (H7b). |
| [[../decisions/ADR-032-plugin-runtime-wasm-components|ADR-032]] | § 6 + [[../research/plugin-tech-comparison|comparison]] § 5: the bridge pattern (`event.source === frame.contentWindow`, method allowlist, frame label). No second protocol, no WASM methods. |

## Scope

### In scope

PRD-051 § Scope per slice, in five cards (one PR each):

| # | Card | Size | Blocked by |
| - | ---- | ---- | ---------- |
| 1 | [[../board/html-pages-view|html-pages-view]] | M | — |
| 2 | [[../board/html-pages-edit|html-pages-edit]] | S | html-pages-view |
| 3 | [[../board/html-pages-share|html-pages-share]] | M | html-pages-view |
| 4 | [[../board/html-pages-bridge|html-pages-bridge]] | M | html-pages-view |
| 5 | [[../board/html-pages-storage|html-pages-storage]] | M | html-pages-bridge |

The epic's single L "bridge and storage" slice is split in two PRs (bridge, then storage). H2b
and H6b are unchanged: storage is a bridge method.

### Out of scope

PRD-051 § Non-goals: anonymous write (H11a), folder or file ACLs (H12a), notes published as pages,
a second origin, running HTML on the server, a module flag (H14a). Also not asked by PRD-051:
creating a new `.html` file from the app, and rename / move / delete of a page from the tree
(listed in the epic's § Deferred work).

## Technical approach

### 1. Viewer — `html-pages-view` (server + SPA)

- **Index** (`index.rs`, the attachment walk of `attachments.rs`): record `.html` / `.htm` files
  (any case) as a third kind, `pages`, with their size, under the same walk rules (content roots,
  no symlink, no segment starting with `.`). They are neither notes nor attachments; the
  attachment allowlist (`attachments::TYPES`) does not change.
- **Routes** (new `pages.rs`, merged in `server.rs` like `attachments::routes()`):
  `GET /api/pages` → `{ pages: [{ path, size }], truncated }` and `GET|HEAD /api/pages/{*path}`.
  Add `/api/pages` to the `ui` list of `server.rs::need`: `Need::Ui(Read)`, so `device_route` and
  `proxied_route` include it with no other change. A served file must be in the index, its folder
  must resolve to itself, opened once `O_NOFOLLOW` as a regular file (the `Vault::open_attachment`
  checks, without `attachments::sniff`); size checked on the open handle before any byte: over
  25 MiB → 413. Headers: one `pages::HEADERS` constant set holding ADR-033's CSP verbatim,
  `Content-Type: text/html; charset=utf-8`, `nosniff`, `Referrer-Policy: no-referrer`, CORP
  `same-origin`, `Cache-Control: private, no-cache`.
- **Remote** (`remote.rs`, next to the attachment branch at `remote::proxy`): for
  `/api/pages/{*path}` drop the upstream security headers and set `pages::HEADERS` locally (H13a),
  as `attachments::safe_headers` is used today. `/api/pages` listing relays as a plain call.
- **SPA**: `useVaultTree` fetches `GET /api/pages` (and again on the events that refetch
  attachments) and adds page entries with their own icon (a 403 or 404 on `/api/pages` from an
  older remote server means "no pages", never an error state); route
  `pages/v/[vault]/p/[...path].vue` renders a `ShellHtmlPage` component: a chrome label outside the
  frame (file name + "HTML page, sandboxed", tokens only), then
  `<iframe sandbox="allow-scripts allow-forms allow-downloads" allow="" referrerpolicy="no-referrer"
  src="/api/pages/<path>?vault=<vault>">`. The sandbox string is one exported constant
  (`utils/html-page.ts`) asserted by a Vitest test. A 413 shows a "too large" state, not the frame.
  i18n keys EN + FR. Mobile: the frame fills the content area; controls follow `DESIGN.md`.
- **Tests**: `tests/pages.rs` (index kinds, 413 before the body, symlink and dot segment refused,
  headers exact, no `allow-same-origin` in the CSP, attachment route 404 for `.html`); rows in
  `tests/solo_lock.rs` and `tests/team_mode.rs` (read role, device credential reads);
  `tests/remote_proxy.rs` (the local CSP replaces an upstream one); `desktop::route` untouched
  (existing tests); Playwright `e2e/parity/html-pages.spec.ts`, app target only: open a fixture page,
  `parent` access throws, the iframe `sandbox` has no `allow-same-origin`, a page `fetch` of
  `/api/notes` does not reach the vault with the session, 413 state. The parity instances serve
  `http://127.0.0.1`, where `connect-src https:` blocks that fetch before any request: there the
  test asserts the block (a `securitypolicyviolation` / rejected fetch) and that no request
  reaches the server; the cookieless `https` case is ADR-033's reasoning, asserted only where a
  CI target serves `https`. WebKitGTK only if the window build runs in CI.
- `pnpm run parity` unchanged: the parity fixtures have no `.html`; the index's note answers do not
  change.

### 2. Edit — `html-pages-edit` (SPA + server)

- **Route**: `PUT /api/pages/{*path}` JSON `{ text, expectedContentHash }` (`Need::Ui(Write)` from
  the same `need` line) → `{ contentHash }`. The 25 MiB cap (H8b) counts the **decoded text in
  UTF-8 bytes**, not the JSON body. The route opts out of `DefaultBodyLimit` (the router's
  `BODY_LIMIT` is 16 MiB) for its own JSON body bound, `pages::BODY_LIMIT`, sized for JSON escaping
  of 25 MiB of HTML; a body over it is 413 before parsing (a text dense in `\u` escapes can hit it
  below 25 MiB: stated in the PR and the guide). A mismatch is `409 conflict` + `contentHash`, a
  missing file `409 gone`, as a note save. The write uses the note write guards (containment, no
  symlink, no dot segment, content roots), the atomic write and `vault.rs::keep_bom` (the file's
  BOM kept, never added); no file creation. A save emits a vault event (reason `page`, its path)
  so the snapshot debounce and the sync scheduler see it like a note write; on a GitHub vault it
  checks `Snapshotter::tree_room` (`507 tree-limit`), as an upload does.
- **Base hash**: `GET /api/pages/{*path}` answers an `ETag` (the content hash); the editor reads
  that only, because the relay keeps `ETag` (`remote::KEPT`) and drops other headers.
- **Byte round-trip** over a JSON string: the editor opens only a UTF-8 file (else the page stays
  viewable and the editor says "not UTF-8", nothing saved); the BOM is kept by the server; line
  endings are kept by setting CodeMirror's `EditorState.lineSeparator` to the file's own (`\r\n`
  or `\n`; `SourceEditor` does not do this today). **Open at card intake**: a file with mixed line
  endings (CodeMirror cannot keep them: refuse to edit, or save with one ending).
- **Remote**: the relay reads a body with `axum::body::to_bytes(body, BODY_LIMIT)`
  (`remote.rs::proxy`, 16 MiB), so a 16–25 MiB page could not be saved on a remote vault. The
  card gives `PUT /api/pages/{*path}` the same `pages::BODY_LIMIT` in the relay (one branch next to
  the attachment upload's); the remote enforces the text cap. Writes need the write role there.
- **SPA**: `ShellHtmlEditor.vue` + `utils/source-view/html.ts` (`@codemirror/lang-html`), loaded
  as a lazy chunk from the page view; an Edit / View toggle shown to writers only (`vaultRights`).
  ESLint: the exception lists in `apps/web/eslint.config.mjs` and the root `eslint.config.mjs` add
  that one component. `packages/editor-blocks` does not import it.
- **ADR-030**: amended in the same PR (CodeMirror is no longer "Markdown source view only").
- **Tests**: route rows (write role, device follows the role), `tests/pages.rs` round-trip (BOM
  kept, CRLF kept, LF kept), non-UTF-8 not editable, 409, over-cap text refused with nothing
  written, the save event, the GitHub tree cap; `tests/remote_proxy.rs`: a 20 MiB save relays;
  Vitest for the lazy import, the line separator and the role gate; the viewer's browser
  assertions still pass.

### 3. Share — `html-pages-share` (server + SPA)

- **Table** `page_link` in `fluffmind.db` (migration): `id`, `vault`, `path`, `token_key`
  (`auth::token_key` of an `auth::random_token`), `created_by`, `created_at`, `expires_at` (null =
  until revoked); table `page_view`: `key` (hashed view id), `link_id`,
  `expires_at` (5 min). Revoke deletes the row (no `revoked_at`) and its pending views; an expired
  link's views answer 404. Removing a vault
  (`/api/admin/vaults`) deletes its `page_link` and `page_view` rows in the same step.
- **Owner routes**: `GET|POST /api/vaults/{vault}/pages/links`, `DELETE …/links/{id}`
  (`Need::Vault(vault, Owner)` through the existing `/api/vaults/` branch; not on `device_route`,
  not relayed; the open instance gets 404). POST `{ path, expiry: "7d" | "<n>d" (1–30) | "never" }`,
  default 7 days; only an indexed page; answers the URL once (the token is never stored in plain).
- **Public routes**: `need()` returns `Public` for `/s/<token>` and `/s/v/<id>` only (one segment
  each, no deeper path; any other `/s/…` is 404, never the SPA). `gate` lets those two through on a
  solo lock too. `GET /s/<token>`: wrapper HTML from the binary (like `lock.html`: no SPA, no page
  script), label outside the frame, mints a view id and frames `/s/v/<id>`. `GET /s/v/<id>`:
  consumes the id, serves the file with ADR-033's headers. Both: no `Set-Cookie` (also when
  `fm_session` arrives), `X-Robots-Tag: noindex`, `Cache-Control: private, no-store`,
  `Referrer-Policy: no-referrer`. Unknown / expired / revoked / spent → 404.
- **Limits**: a mint limiter and a failed-lookup limiter of their own (per client, `forward.rs`
  client address rules), not the login counters: 30 views and 10 failed lookups per minute, then
  429 with `Retry-After` (maintainer, 2026-12-23).
- **Lifetime of a link** (maintainer, 2026-12-23): Q1, a team link answers 404 while its creator
  is not an active owner of the vault. Q2, moving, renaming or deleting the page, or a folder
  that holds it, in the app revokes its links; Git, sync and disk changes leave the link on its
  path. Q3, over the failed-lookup limit the client is blocked entirely, valid links included.
- **SPA**: a "Share…" action on a page (owners only, hidden on remote vaults and for a device):
  expiry choice (7 days default, up to 30, "Until revoked" explicit), the residual text (H4b, H15b),
  copy link, the link list with revoke. On the desktop window the link opens with `window.open`
  (`desktop::leaves` sends it to the browser); add `/s/` to `desktop::LINKS_JS`'s browser paths;
  `desktop::route` unchanged.
- **Docs**: a public-links section in `apps/docs/guide/` (epic § Deferred work: on this card).
- **Tests**: `tests/page_links.rs` (expiry choices, 404 cases, spent / pending views dropped on
  revoke, no `Set-Cookie`, limiters separate from login, solo lock not 401, deeper `/s/` path 404);
  route-table rows; remote create refused; Playwright: frame `location` and `document.referrer`
  never hold the token, second load of the view id 404, `parent` throws.

### 4. Bridge — `html-pages-bridge` (SPA + server)

- **Parent**: `ShellHtmlPage` listens to `message` and accepts only `event.source ===
  iframe.contentWindow`; requests `{ id, method, params }`, answers `{ id, result | error }`;
  method allowlist; frame label stays. No listener on `/s/…` (the wrapper is not the SPA).
- **Grants**: a grant names one file the page may read (per file, H2b). Stored in `fluffmind.db`
  table `page_grant`; routes under `/api/vaults/{vault}/pages/grants`. The grant UI states H4b's
  consequence. The parent performs the read with the session (`GET /api/notes/{id}`) only for a
  granted file.
- **Route class**: today any `/api/vaults/{vault}/pages/…` path falls to
  `Need::Vault(vault, Owner)` (`server.rs::need`, the "grants and invitations" line), which is not
  a `device_route` and not `proxied_route`. The card adds an explicit `need` branch for the grant
  routes with the role its intake settles, and their `device_route` / relay rows.
- **Open at card intake** (grill the maintainer, PRD-051 does not answer them): whose grant it is
  (per user or for every reader of the vault), so which role manages grants (read or owner); the
  read methods offered (note text only, or attachments too); whether a grant survives a move of the
  page or of the file; and whether grants work on a remote vault (then the routes join `path_vault`,
  so a device credential opens them and the relay carries them) or stay local-only (the bridge is
  then off on remote vaults).
- **Tests**: route rows; a message from another window is ignored; an ungranted read refused; a
  browser test on the bridge plus the viewer's `parent` / sandbox assertions.

### 5. Storage — `html-pages-storage` (server + SPA)

- Bridge methods `storage.get|set|remove|keys`; table `page_store` in `fluffmind.db` keyed by
  vault + page path (+ user, per intake); routes under `/api/vaults/{vault}/pages/store`; a write
  past the quota is refused and the old value stays (one transaction). Not `localStorage`, not
  `allow-same-origin` (H6b).
- **Route class**: like the grants, `/api/vaults/{vault}/pages/store` would fall to
  `Need::Vault(vault, Owner)`, not a device route, not relayed; the card adds an explicit `need`
  branch with the role its intake settles (a reader's page writing its store), plus route rows.
- **Open at card intake**: quota size, per user or shared per page, what happens to the data when
  the page moves or is deleted, and whether the store works on a remote vault (`path_vault`, device
  and relay) or stays local-only. Removing a vault drops its `page_store` rows.
- **Tests**: quota refusal keeps the previous value; route rows; a browser round trip through the
  bridge.

## Tasks

- [ ] [[../board/html-pages-view|html-pages-view]] index kind, `/api/pages`, CSP, iframe page, remote CSP, tests.
- [x] [[../board/html-pages-edit|html-pages-edit]] CodeMirror HTML mode, save route, ADR-030 amended.
- [ ] [[../board/html-pages-share|html-pages-share]] `page_link` / `page_view`, `/s/` wrapper and view id, owner UI, guide.
- [ ] [[../board/html-pages-bridge|html-pages-bridge]] `postMessage` bridge, per-file grants.
- [ ] [[../board/html-pages-storage|html-pages-storage]] key-value storage with a quota.

Order: view → (edit ∥ share ∥ bridge); bridge → storage.

## Risks & mitigations

| Risk | Mitigation |
| ---- | ---------- |
| `allow-same-origin` added later by mistake | One sandbox constant on each side, a Rust test on the CSP string, a Vitest test on the attribute, the browser `parent` test; every later card keeps them. |
| A 25 MiB page served before the cap is checked | Size read on the open handle before the first byte; a test with a sparse 26 MiB file. |
| The remote answers weaker headers | The proxy sets `pages::HEADERS` itself; test in `tests/remote_proxy.rs`. |
| `/s/` path falls through to the SPA without a session | `need` matches one segment only; a test for `/s/a/b` and `/s/v/a/b`. |
| Long-lived token leaks from the page | H15b view id; `no-referrer` on both responses; the browser test. |
| The `https` fetch test cannot run on the `http` parity instance | Assert the CSP block on `http`, and the cookieless request where CI serves `https` (or a unit test of the cookie rules); state which in the PR. |
| Bridge grants become a second ACL | Grants are data handed to one page, checked in the parent; the vault role still gates every read (H12a). |

## Test plan

- [ ] `cargo test`: `tests/pages.rs`, `tests/page_links.rs`, route rows in `tests/solo_lock.rs` and
      `tests/team_mode.rs` (device rows), `tests/remote_proxy.rs`.
- [ ] Vitest: sandbox constant, tree entries, editor gate, bridge message filter.
- [ ] Playwright (app target): `e2e/parity/html-pages.spec.ts` (viewer, edit, share, bridge
      groups as each card lands).
- [ ] `pnpm run parity` unchanged.

## Verification

- [ ] `pnpm lint`, `pnpm typecheck`, `pnpm test`; `mise exec -- cargo fmt --check`,
      `mise exec -- cargo clippy --all-targets -- -D warnings`, `mise exec -- cargo test`
- [ ] `cda-design-loop` 375 / 768 / 1440, both themes, on the viewer, the editor, the share dialog
      and the grant UI
- [ ] Root `AGENTS.md` (routes, tables, headers), `apps/web/AGENTS.md`, `CHANGELOG.md`; PRD-051
      success metrics measured, status `shipped` after the last card
