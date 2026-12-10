# PRD-046 — Images and PDFs in notes (attachments)

- **Status**: shipped (A1a–A4, 2026-12-09; approved by the owner decisions M1a, M2a, M3, M4a, M5, 2026-12-08: § 2; open questions Q1–Q7 answered 2026-12-09: § 9). **M1a superseded for new uploads** by [[PRD-048-media-rework|PRD-048]] (2026-12-10, [[../foam/decisions/ADR-029-attachments-next-to-notes|ADR-029]]): files go to `<note's folder>/attachments/`, show in the tree and convert between embed and link.
- **GitHub**: none (board: [[../foam/board/epic-attachments|epic-attachments]])
- **Date**: 2026-12-08
- **Tags**: #product #editor #security #storage

## 1. Problem

A note can only hold text today. The editor turns a line that is just `![alt](url)` into an
image block (`ImageBlock.vue`, slash command "Image"), but the URL must already exist somewhere:
there is no way to put a screenshot, a photo or a PDF **into the vault** from the app, the server
has no route that answers a non-note file, and Obsidian embeds (`![[photo.png]]`) render as text.
People who come from Notion or Obsidian expect to paste a screenshot and see it, and to keep PDFs
next to the notes that talk about them. PRD-044 skipped cover images for the same reason: "needs
asset storage conventions in the vault". This PRD sets those conventions.

## 2. Owner decisions (2026-12-08)

| # | Question | Answer |
| - | -------- | ------ |
| Goal | What do we build? | Like Notion / Obsidian: **upload and display images inside pages; display and open PDFs; link to PDFs and images.** |
| M1a | Where do uploaded files go? | An **`attachments/` folder at the vault root**. A name collision gets a suffix `-1`, `-2`, …; the original extension is kept; file names are sanitized. |
| M2a | What does the note contain? | The app **writes standard Markdown** `![alt](attachments/photo.png)`, as a **path relative to the note** so it also renders on GitHub. It also **renders Obsidian embeds** `![[photo.png]]` / `![[doc.pdf]]` and **links** `[[doc.pdf]]` / `[[photo.png]]`, resolved like Obsidian: exact path, else the only file with that name in the vault. |
| M3 | How are files added? | **Drag and drop**, **paste from the clipboard**, and a **toolbar button**. |
| M4a | How do PDFs show? | An **inline preview in the page with the browser's native PDF viewer**, plus a click to open it full screen / in a new tab. Links to PDFs and images open them. |
| M5 | Limits and safety | **25 MB per file.** Allowed: **png, jpg/jpeg, gif, webp, avif, svg, pdf.** SVG is **only ever displayed through `<img>`** (no inline SVG, no script). On GitHub vaults attachments are **committed as they are, no Git LFS in v1**. |

M2a left one point to settle: relative to the note or to the vault root. **Relative to the note**
(technical choice, ADR-026 § 2): from `projects/plan.md` the app writes
`![](../attachments/photo.png)`. That is the only form that renders the same on GitHub, in VS Code /
Foam, in Obsidian (its "relative path" setting) and in any CommonMark tool. `attachments/photo.png`
without `../` resolves next to the note everywhere except Obsidian's own vault-root mode, so it breaks
on GitHub as soon as the note sits in a folder; `/attachments/photo.png` works on GitHub but means
the file system root to most local tools. The cost of relative paths, a moved note pointing at the
wrong folder, is covered by the reader's fallback (§ 6, "Resolution") and by Q2 (§ 9).

## 3. Goals

- [x] Paste a screenshot, drop a file or pick one with a button: the file lands in the vault's
      `attachments/` folder and the note gets one Markdown line that shows it.
- [x] Images render inside the page for `![alt](path)` (the app's own lines and hand-written ones)
      and for Obsidian `![[photo.png]]`.
- [x] PDFs show an inline preview (`![[doc.pdf]]` or `![](../attachments/doc.pdf)`) with an "Open"
      action (new tab, the browser's full viewer).
- [x] Links `[[doc.pdf]]`, `[[photo.png]]` and `[text](../attachments/doc.pdf)` open the file.
- [x] The `[[` link picker also suggests attachments.
- [x] A served file can never run script in the app's origin, whatever its name or content.
- [x] Attachments follow the vault's access rules exactly like its notes (solo lock, team grants,
      device credentials of PRD-045, read-only grants). A remote server's vault (PRD-045) is
      read-only for attachments: upload and delete are not relayed yet
      (`foam/board/remote-servers-attachment-writes.md`; the SPA hides those controls there).

## 4. Non-goals (v1)

- Other file types (audio, video, Office documents, archives, HTML, Markdown uploads). The
  allowlist is the 7 types of M5.
- Git LFS, or any per-file size rule on GitHub vaults beyond the 25 MB upload cap (M5).
- Renaming or moving an attachment from the app (deleting one is in v1, Q5); a note's rename, move
  or delete never touches its attachments; no "still used by N notes" check, orphan detection or
  cleanup. Files stay manageable through the file system or Git.
- Stripping photo metadata (EXIF, GPS location): files are stored byte for byte (Q6).
- Storage quotas or upload rate limits (Q7).
- Rewriting relative links when a note moves (Q2). **Superseded 2026-12-09** by owner decision D2a
  of [[PRD-047-tree-move|PRD-047]]: a move or rename rewrites the links to the moved notes, folders
  and attachments vault-wide ([[../foam/decisions/ADR-028-link-rewrite-on-move|ADR-028]]); an
  attachment still never moves alone, only with its folder.
- Images inside a sentence (an image is its own line, as today), resizing, captions, galleries,
  cover images (`DESIGN.md` still says "No cover images"), thumbnails, image editing or conversion.
- Attachment previews for other vaults' files; cross-vault embeds.
- Attachments in the graph, backlinks or search: those stay notes only (an embed is still parsed as
  an unresolved wikilink target, as today; no parity change).
- Agent and MCP tools for attachments (Q3): `read_note` returns the Markdown as it is.
- HTTP range requests, streaming of very large PDFs, a PDF viewer of our own (pdf.js).
- A Content-Security-Policy for the SPA itself (a separate hardening topic; this PRD only sets the
  headers of served attachments).

## 5. Users & scenarios

| Persona | Scenario |
| ------- | -------- |
| Solo owner, laptop | Takes a screenshot, pastes it into `projects/plan.md`. A placeholder shows "Uploading…", then the image. The file is `attachments/pasted-20261208-143012.png`; the note has `![](../attachments/pasted-20261208-143012.png)`. The image block asks for an alt text, as it does today. |
| Obsidian user | Opens a vault that already has `![[diagram.png]]` and `[[spec.pdf]]` with files in `assets/`. The diagram shows in the page; the PDF link opens the PDF in a new tab. Nothing is moved or rewritten. |
| Team member, `write` grant | Drops `Contract (final).pdf` on a note. It is saved as `attachments/Contract-final.pdf` (or `-1` if taken) and previewed inline; a colleague with a `read` grant sees the preview but has no upload button and gets 403 if they try. |
| GitHub vault | The upload is committed by the next snapshot with the note; on github.com the note shows the image because the path is relative. |
| Phone | No inline PDF viewer on most mobile browsers: the PDF shows as a file card (name, size) with "Open". Upload from the `⋯` menu in the bottom bar. |
| Attacker with `write` grant | Uploads `evil.svg` with `<script>`, or an HTML file renamed `photo.png`. The SVG is displayed through `<img>` and, opened directly, under a CSP sandbox: no script runs. The fake PNG fails the magic-byte check: 415. |

## 6. Requirements

### Functional — server (any vault, solo or team)

- [ ] **Upload** `POST /api/attachments?vault=<v>&name=<original file name>`, raw file bytes as the
      body with `Content-Type: application/octet-stream` (the only non-JSON write the gate accepts:
      ADR-026 § 4). Answers `201 { path, name, size, type }` (`path` is vault-relative, e.g.
      `attachments/photo-1.png`). Needs the `write` role on the vault.
- [ ] The file goes to `attachments/` at the vault root, or inside the first content root when the
      vault sets `content_roots` (Q1) (created if missing), under a sanitized name
      (§ 6, "File names"), with `-1`, `-2`, … before the extension on a collision (never overwrites, also on a
      case-insensitive file system).
- [ ] **Serve** `GET /api/attachments/{path}?vault=<v>` (and `HEAD`) for any file of an allowed
      type anywhere in the vault's readable area (the index's area: content roots, hidden folders and
      `IGNORED_DIRS` excluded), not only `attachments/` (Obsidian vaults keep images anywhere).
      Needs the `read` role.
- [ ] **List** `GET /api/attachments?vault=<v>` → `{ attachments: [{ path, size }], truncated }` for
      the link picker and embed resolution (at most 20 000 entries). Needs the `read` role.
- [ ] An upload sends a vault event (`change: "attachment"`, `id: <path>`) through the same path as a
      note write, which also schedules the vault's snapshot.
- [ ] **Delete** `DELETE /api/attachments/{path}?vault=<v>` (Q5, JSON body `{}` like every write):
      any attachment of the index (not only `attachments/`), the `write` role, never a symlink;
      answers `{ path, deleted: true }` and sends the same vault event as an upload. On a GitHub
      vault the next snapshot commits the removal; the file stays in the history.
- [ ] A note's rename, move or delete does not touch attachments.

### Functional — editor and SPA

- [ ] **Add files** three ways, all sending the same upload: paste (clipboard files, e.g. a
      screenshot), drag and drop of files on the editor (a block drag keeps working), and an "Attach
      file" button (top bar on desktop, the bottom bar's `⋯` menu on mobile) plus a slash command
      "Image or file". Several files → one upload and one line each, in order.
- [ ] While uploading: a placeholder line ("Uploading photo.png…"); on success it becomes
      `![](<relative path>)` for an image or a PDF; on failure it is removed and an error toast says
      why (too large, type not allowed, no permission, network).
- [ ] **Render images** for a line that is only `![alt](path)` or only `![[target]]` /
      `![[target|alt]]` (Obsidian), through the existing image block; the Markdown text is kept
      byte for byte on save.
- [ ] **Render PDFs** for the same two line forms when the target is a `.pdf`: inline preview with
      the browser's PDF viewer (desktop), file card on narrow screens or when the browser has no
      inline viewer; "Open" opens `/api/attachments/…` in a new tab.
- [ ] **Links** `[[doc.pdf]]`, `[[photo.png]]`, `[text](relative/path.pdf)` to an allowed type open
      the file in a new tab (`rel="noopener noreferrer"`); an unresolved one shows the `wikilink`
      unresolved style without "Create note".
- [ ] **Link picker** (`[[`): attachments appear in their own group after notes; picking one inserts
      `[[<name or path>]]` (the shortest form that resolves uniquely, Obsidian's rule).
- [ ] Remote images (`https://…`) keep rendering as today (Q4).
- [ ] i18n EN/FR for every string; `DESIGN.md` gets the new components before the UI (upload
      placeholder, attachment file card, PDF frame, broken embed).

### Resolution (client, one pure function with unit tests)

From the note id and the written target:

1. Standard Markdown `path` (percent-decoded): relative to the note's folder; `..` above the vault
   root → unresolved. Not found → the same path from the vault root (Obsidian's vault-root mode,
   and old links after a note moved). Not found → the only attachment with that file name.
2. Obsidian `![[target]]` / `[[target]]`: the exact vault path, else the only attachment with that
   file name (case-insensitive, like `resolveWikilink` in `utils/shell.ts`). Several → unresolved
   ("2 files named photo.png").
3. `http:` / `https:` URLs stay as they are. `img src` accepts `http:`, `https:` and relative paths
   only (`javascript:`, `data:`, `file:`, `mailto:` … refused; today `ImageBlock.vue` binds any
   URL); links keep today's `sanitizeLinkUrl` rules (`mailto:` and `tel:` stay allowed). One
   function with an image mode, not a second sanitizer.

### Non-functional / security

- [ ] **Path safety on upload and serve:** paths pass the vault's `join_relative` rules; no segment
      may start with `.` (`.git`, `.obsidian`, hidden files, temp files); the canonical path stays
      inside the vault and its content roots; no symlink is followed (the `attachments/` folder
      itself included: a symlinked `attachments/` → 409, the upload is refused).
- [ ] **Access:** the same gate as notes (`server.rs::need` `Ui` class): solo lock, team role per
      vault (`read` serves and lists, `write` uploads), PRD-045's device bearer (RS1 allows `Ui`
      routes); an agent token is not a credential there (401). Listed in `tests/solo_lock.rs` and
      `tests/team_mode.rs`.
- [ ] **Type by content:** the extension must be in the allowlist **and** the first bytes must match
      that type (PNG, JPEG, GIF, WebP, AVIF, PDF magic bytes; SVG = optional BOM and whitespace, then
      `<?xml`, `<!--`, `<!DOCTYPE svg` or `<svg`, with an `svg` root; XHTML refused). Mismatch → 415
      on upload and on serve. `Content-Type` is the sniffed type, never the client's. Serving opens
      the file once without following symlinks, checks it is a regular file and sniffs and streams
      from that same handle.
- [ ] **Response headers** of a served file: `X-Content-Type-Options: nosniff`; CSP
      `default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'self'; sandbox` for every type
      but PDF (scripts blocked even when an SVG is opened as a page); PDF:
      `default-src 'none'; frame-ancestors 'self'` without `sandbox`, which breaks the browsers'
      PDF viewers (ADR-026 § 5);
      `Content-Disposition: inline; filename=…` (only allowlisted types are ever served);
      `Cross-Origin-Resource-Policy: same-origin`; `Cache-Control: private, no-cache` with an `ETag`.
- [ ] **SVG** is only shown through `<img>` in the app (never `v-html`, `<object>` or inline SVG).
- [ ] **Size:** 25 MiB per file (26 214 400 bytes), checked against `Content-Length` before reading
      and **while streaming** to a temp file (never buffered in memory); over the cap → 413 and the
      temp file is removed. The route has its own limit instead of the router's 16 MiB `BODY_LIMIT`.
      An upload that sends no byte for 30 s is aborted (408).
- [ ] **CSRF:** the upload accepts `application/octet-stream` only (not CORS-safelisted, so a
      cross-site page cannot send it without a preflight the server never grants); `multipart/*`,
      `text/plain` and form encodings → 415; `Sec-Fetch-Site: cross-site` → 403. Every other write
      keeps the JSON rule.
- [ ] **File names:** NFC, control and format characters removed (bidi overrides, zero-width), path
      separators and `<>:"/\|?*#%[]()^` removed, spaces → `-` (repeated dashes collapsed), no leading
      dot or dash, no trailing dot or space, Windows reserved stems (`CON`, `PRN`, `AUX`, `NUL`, `COM0-9`, `LPT0-9`) suffixed, stem
      at most 80 characters, empty → `file`, extension lower-cased.
- [ ] **Git:** an upload is committed by the existing snapshot (`git add -A`, ADR-021 R3) and pushed
      as any file; a temp file being streamed never makes the vault look dirty nor gets committed
      (`status --porcelain` and `add` exclude it). ADR-024's tree caps (2 GiB, 200 000 files) are
      only checked on upstream trees today, so on a GitHub vault an upload that would take the
      tracked tree over them is refused (`507 tree-limit`, ADR-026 § 7). No LFS (a `.gitattributes`
      filter stays refused).
- [ ] **Remote servers (PRD-045):** a remote vault's attachments go through the local proxy (RS3)
      with the same 25 MiB upload cap, and the local binary sets its own security headers on the
      answer (ADR-026 § 8).

## 7. Related project memory

- ADRs: [[../foam/decisions/ADR-026-vault-attachments|ADR-026]] (this feature),
  [[../foam/decisions/ADR-021-rust-core-single-binary|ADR-021]] (files-first vaults, snapshots),
  [[../foam/decisions/ADR-024-github-vault-deploy-keys|ADR-024]] (tree caps, no filter driver),
  [[../foam/decisions/ADR-025-remote-servers-local-proxy|ADR-025]] (device credential, proxy
  allowlist), [[../foam/decisions/ADR-012-workspace-content-roots|ADR-012]] (content roots),
  [[../foam/decisions/ADR-008-inline-rich-contenteditable|ADR-008]] (editor scope)
- PRDs: [[PRD-044-ui-redesign|PRD-044]] (cover images skipped for lack of asset conventions; image
  block), [[PRD-045-remote-servers|PRD-045]] (device routes, proxy)
- Code: `crates/fluffmind-server/src/server.rs` (`need`, `gate`, `is_json`, `BODY_LIMIT`, `emit`),
  `vault.rs` (`join_relative`, `contained`, `writable`, `write_lock`), `index.rs` (`walk`,
  `IGNORED_DIRS`, `in_content_roots`), `snapshot.rs` (`git add -A`, tree caps), `fsio.rs`;
  `packages/editor-blocks/src/components/ImageBlock.vue`, `mdast-to-blocks.ts`,
  `blocks-to-markdown.ts`, `slash-commands.ts`, `LineBlock.vue` (paste), `BlockEditor.vue` (drop);
  `apps/web/app/components/shell/InlinePrompt.vue`, `utils/shell.ts` (`resolveWikilink`)

## 8. What exists today (2026-12-08)

- Image block for a line that is only `![alt](url)`; any URL is bound to `<img src>` unchecked
  (remote `https://` images render; a relative path does not, there is no route to serve it).
- Paste inserts `text/plain` only (files dropped); drop handles block reordering and board cards
  only; the `[[` picker lists notes only.
- `![[x.png]]` is extracted by the parser as a wikilink to `x.png` that never resolves.
- The index and `GET /api/notes` see `.md` files only (`scripts/parity/fixture/attachments/readme.txt`
  checks that a non-note file is ignored).
- Snapshots `git add -A` the whole vault, so hand-placed binaries are already committed.
- The gate accepts JSON writes only (415 otherwise); one 16 MiB body limit for the router.
- No `Content-Security-Policy` anywhere; `nosniff` on static build files and the lock page only.

## 9. Decisions on the open questions (owner, 2026-12-09)

Asked on 2026-12-08 with the planner's recommendation; the owner answered all seven on 2026-12-09.
None is open any more: the cards follow these answers unconditionally.

| # | Question | Recommendation (2026-12-08) | Owner (2026-12-09) |
| - | -------- | --------------------------- | ------------------ |
| Q1 | A vault with `content_roots` (e.g. only `docs/` of a code repository): `attachments/` at the vault root sits outside the readable and writable area. | Use `attachments/` inside the first content root (`docs/attachments/`). Without content roots it is the vault root, as M1a says. Writing outside the roots would break ADR-012's promise that the app only touches those folders. | **Yes**: inside the first content root. |
| Q2 | Moving a note to another folder depth breaks its relative image links on GitHub (the app still shows them through the vault-root and file-name fallbacks). Rewrite them on move? | No in v1. Note moves do not rewrite wikilinks either; add a card if it bites. | **Yes (no rewrite in v1).** Superseded 2026-12-09 by [[PRD-047-tree-move|PRD-047]] D2a: links are rewritten on move ([[../foam/decisions/ADR-028-link-rewrite-on-move|ADR-028]]). |
| Q3 | Agents: an MCP / agent tool to upload or read attachments? | No in v1. `read_note` returns the links; binary content over MCP needs its own size and type rules. | **Yes (no MCP or agent attachment tool in v1).** |
| Q4 | Remote `https://` images load straight from third-party hosts (they see the reader's IP; no CSP limits it). Keep? | Keep (Notion and Obsidian do the same); a later SPA CSP card can add an opt-in "block remote images". | **Yes**: remote `https://` images keep rendering. |
| Q5 | Delete an attachment from the app? | No in v1: files are removed through the file system or Git; an app delete needs a "still used by N notes" check. | **Yes, delete is in v1**: anyone who may write notes in the vault (`write` role) may delete an attachment, `DELETE /api/attachments/{path}` (A1b); the button is A2 (image block) and A3 (file card). No "still used by" check in v1. On a GitHub vault the file stays in the repository's history (the docs say so). |
| Q6 | Strip EXIF metadata (GPS location of phone photos) on upload? | No in v1, files kept byte for byte (as Obsidian does); stripping JPEG EXIF also drops the orientation tag (photos turn sideways) unless the image is re-encoded. | **No stripping**: files are stored byte for byte. The user docs say that photo metadata (e.g. the GPS location) is kept. |
| Q7 | A storage quota per vault or per user? | No quota in v1: disk is the operator's, uploads are capped per file (25 MiB) and GitHub vaults by the tree cap (§ 6 Git). | **None**: no per-vault or per-user quota and no upload rate limit beyond the per-file cap and the GitHub tree cap. |

## 10. Success metrics

- Paste a screenshot → visible in the page in ≤ 2 s on loopback; the note line renders on github.com
  after the next snapshot of a GitHub vault.
- An Obsidian vault with `![[...]]` images shows them with no change to its files.
- Every guard test of A1a and A1b passes (traversal, symlink, type, size, CSRF, role, device bearer,
  tree cap).

**Measured (A4, 2026-12-09)** by `e2e/parity/attachments.spec.ts` (CI job `parity-ui`, app target,
headless Chromium, a debug binary on loopback) and the server's `cargo test`:

| Metric | Result |
| ------ | ------ |
| Paste a screenshot → visible | 132–137 ms (three runs) from the paste event to the image loaded in the page; the test fails past 2 s. |
| Renders on github.com | The note line is `![](../attachments/pasted-YYYYMMDD-HHMMSS.png)`, relative to the note (asserted on disk), the form GitHub renders; the file is committed by the vault's next snapshot like any file (R3). Not checked on github.com itself: no GitHub vault in CI. |
| Obsidian embeds | `![[diagram.png]]` with the file in `assets/` loads in the page, and the note's bytes are unchanged after it is opened and shown (A4 test); `![[a.png\|alt]]` round-trips byte for byte (A2 unit tests). |
| Guard tests | `tests/attachments.rs` (A1a: traversal, hidden folders, content roots, symlinks, type by content, headers), `tests/attachment_upload.rs` (A1b: size with and without `Content-Length`, idle 408, CSRF content type and `Sec-Fetch-Site`, name sanitizer, collisions, symlinked folder, interrupted upload, delete), the route rows of `tests/solo_lock.rs` and `tests/team_mode.rs` (lock, role, device bearer) and `tests/github_vault.rs` (tree cap) pass. In the browser, the SVG smoke (a script and an `onload` opened top-level: no dialog) and the HTML-named-`.png` smoke (415, never a page) were checked once to fail with the CSP and the type check removed from `attachments.rs` (card A4). |

Not measured here: the browsers' native PDF viewers (headless Chromium has none: the card's
fallback is asserted; the viewers are the owner's manual check of A3).

## 11. Implementation pointer

Slices on the board: [[../foam/board/epic-attachments|epic-attachments]] — A1a serve, list and
headers → A1b upload → A2 editor upload and image rendering → A3 PDF preview, attachment links and picker → A4 end-to-end
tests and docs. No separate plan file: each card carries its acceptance and guard tests.
