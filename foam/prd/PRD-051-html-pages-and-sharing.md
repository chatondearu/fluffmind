# PRD-051 — HTML pages and sharing

- **Status**: approved (maintainer 2026-12-14, § Decisions)
- **GitHub**: [PR #347](https://github.com/chatondearu/fluffmind/pull/347)
- **Date**: 2026-12-14
- **Tags**: #product #security
- **ADR**: [[../decisions/ADR-033-html-pages-sandbox|ADR-033]] (proposed)
- **Board**: [[../board/epic-html-pages|epic-html-pages]]
- **Research**: [[../research/html-pages-and-sharing|HTML pages and sharing]]

## Problem

A vault can hold a self-contained `.html` file (inline script and style, a small tool). The app
does not run it. ADR-026 serves images and PDFs with a CSP `sandbox` that has no `allow-scripts`,
and the sniffer refuses HTML. Opening that file as the app document would let its script read the
session.

People also want to hand a page to someone who has no account. Team mode already shares a whole
vault. A public link does not exist. An anonymous write would let a stranger replace a file the
owner then runs.

## Users & scenarios

| Persona | Scenario |
| ------- | -------- |
| Vault owner | Opens a self-contained `.html` dashboard in the app. Its scripts run. They do not receive the session. |
| Writer | Edits that file in a CodeMirror HTML mode and saves the bytes back into the vault. |
| Reader | Views the page. The editor is not there. They cannot create a public link. |
| Stranger with the link | Opens a read-only URL with no account and no cookie, until the expiry the owner chose, or until the owner revokes it. |
| Owner of a remote vault | Views the remote file through the local proxy, which sets the CSP. Creates a public link on the server that stores the file. The public URL opens in the system browser. |

## Scope per slice

Order: viewer, then edit, then share, then bridge and storage. The first slice is the viewer
(H9a). Sharing is the next product, not part of that slice. Cards are backlog on the epic.

### 1. Viewer — `html-pages-view` (M)

`.html` and `.htm` files are their own tree entries (H3a). A read role opens one at an app-origin
URL, in an iframe whose sandbox is `allow-scripts allow-forms allow-downloads` and does not
contain `allow-same-origin`. The response CSP carries the same sandbox (H1a, H5b). The page may
`fetch` any `https:` URL (`connect-src https:`). It still has no access to the app origin's
session or the vault API (H4b). Cap 25 MiB (H8b): over that, 413, nothing rendered. Always on, not
a module (H14a). No bridge and no share route in this slice.

### 2. Edit — `html-pages-edit` (S)

A writer saves the file from a CodeMirror HTML mode (H7b). That PR amends ADR-030. A reader does
not see the editor. The file stays a vault file: the Markdown parser does not grow an HTML mode.

### 3. Share — `html-pages-share` (M)

After the viewer. An owner creates a public read-only link for one HTML file (H10 a+b). No
anonymous write (H11a). Accounts keep using vault roles; this link is how a stranger reads
(H12a). Links are created only on the storing server (H13a).

### 4. Bridge and storage — `html-pages-bridge` (L)

Later. A `postMessage` bridge with per-file grants: the parent holds the cookie, public pages get
no bridge, the ADR-032 sketch is the pattern (H2b). Key-value storage goes through that bridge,
with a quota in `fluffmind.db` (H6b). Not browser `localStorage`.

## Non-goals

- Anonymous write, in this work (H11a).
- Grants finer than the vault for accounts: no per-folder and no per-file ACL. Strangers use the
  public link (H12a). The bridge's later per-file grants (H2b) are data the parent may hand one
  page, not a second authz table.
- Notes published as pages, and an HTML fence inside a note.
- A second origin or a second port now (ADR-026, ADR-027). See ADR-033.
- Running the HTML on the server.
- A module flag that hides a file the user put in the vault (H14a).

## Decisions

Maintainer, 2026-12-14. Verbatim. The same note is in the research doc.

| Id | Answer |
| -- | ------ |
| H1a | served app-origin URL, iframe sandbox without allow-same-origin, same sandbox in the response CSP. |
| H2b | later a postMessage bridge with per-file grants (parent holds the cookie, no bridge on public pages, reuse the ADR-032 sketch). |
| H3a | `.html`/`.htm` vault files, own tree entries. |
| H4b | the page may fetch any `https:` URL (connect-src https:; still no access to the app origin / vault API; consequence recorded: a page can send its own text, and later bridge-granted data, to any host). |
| H5b | allow-scripts, allow-forms and allow-downloads (no popups, no top navigation, no modals). |
| H6b | localStorage-like key-value storage via the bridge (with H2b), quota in fluffmind.db. |
| H7b | CodeMirror HTML mode (amend ADR-030 in the edit card's PR). |
| H8b | 25 MiB cap. |
| H9a | first slice = viewer, sharing after. |
| H10 a+b | public link = 32-byte random token, SHA-256 at rest, revocable, read-only, owner-created, no cookie, noindex, its own rate limit, 404 when expired or revoked; expiry chosen by the owner: default 7 days, up to 30 days, OR "until revoked" (no expiry) as an explicit choice. |
| H11a | never anonymous write. |
| H12a | no grants finer than the vault (accounts use vault roles, strangers the public link). |
| H13a | remote HTML viewed through the proxy with the local CSP; links created only on the storing server, never relayed; public URLs open in the system browser. |
| H14a | always on (not a module). |

H10 (a), as asked in the research grill and accepted here, also means: HTML files only, and `gate`
treats the public path as public on a solo lock as well as in team mode. (b) is not the only
mode: "until revoked" is one explicit choice next to a default of 7 days and a maximum of 30.

## Open questions

None.

## Success metrics

- A browser test on the app target opens a vault `.html` file and asserts that access to `parent`
  throws, and that neither the iframe `sandbox` nor the response CSP contains `allow-same-origin`.
- A file larger than 25 MiB answers 413 and is not rendered.
- A page `fetch` of the vault API does not carry the session cookie.
- When the share card has shipped: a GET with no cookie returns the page while the link is live,
  and 404 when it is expired or revoked. No method on that URL writes the file.
- A reader does not see the editor. A writer's save round-trips the file bytes.

## Related project memory

- ADRs: [[../decisions/ADR-033-html-pages-sandbox|ADR-033]], [[../decisions/ADR-021-rust-core-single-binary|ADR-021]], [[../decisions/ADR-025-remote-servers-local-proxy|ADR-025]], [[../decisions/ADR-026-vault-attachments|ADR-026]], [[../decisions/ADR-027-native-desktop-window|ADR-027]], [[../decisions/ADR-030-codemirror-markdown-source-view|ADR-030]], [[../decisions/ADR-031-modules-and-sync-engine|ADR-031]], [[../decisions/ADR-032-plugin-runtime-wasm-components|ADR-032]]
- Research: [[../research/html-pages-and-sharing|html-pages-and-sharing]]
- Board: [[../board/epic-html-pages|epic-html-pages]]

## Implementation pointer

Slices are the epic card. This change does not add a plan file.
