# ADR-026 — Vault attachments: `attachments/` folder, relative Markdown links, served behind the note gate

- **Status**: accepted (owner, 2026-12-08: decisions M1a, M2a, M3, M4a, M5 in [[../../prd/PRD-046-attachments|PRD-046]] § 2; owner answers to PRD-046 Q1–Q7 on 2026-12-09 in its § 9: § 1 and § 3 amended (content roots, delete); the points marked *technical choice* below are the planner's, open to review)
- **Date**: 2026-12-08
- **Tags**: #architecture #storage #security #editor
- **PRD**: [[../../prd/PRD-046-attachments|PRD-046]] · Board: [[../board/epic-attachments|epic-attachments]]
- **Amends**: [[ADR-021-rust-core-single-binary|ADR-021]] (the vault serves non-note files; one non-JSON write), [[ADR-024-github-vault-deploy-keys|ADR-024]] § 3 (its tree caps also gate uploads to a GitHub vault, § 7 below), [[ADR-025-remote-servers-local-proxy|ADR-025]] § 3 and § 6 (device allowlist and proxy allowlist gain `/api/attachments`, with its own body cap)
- **Amended by**: [[ADR-028-link-rewrite-on-move|ADR-028]] (2026-12-09, PRD-047 D2a): a folder the user moves takes its attachments along and the links to them are rewritten (§ 1 "never … moved by the app" now means "never alone"); the server ports § 2's resolution rule for that rewrite (the rule itself is unchanged); PRD-046 Q2 superseded
- **§ 1 superseded by**: [[ADR-029-attachments-next-to-notes|ADR-029]] (2026-12-10, PRD-048): new uploads go to `<note's folder>/attachments/` (existing root files not migrated), and an attachment can be moved or renamed alone from the tree with its links rewritten; § 2–9 stay in force
- **Unaffected**: [[ADR-001-markdown-git-source-of-truth|ADR-001]] (files stay the source of truth), [[ADR-011-agent-tokens-and-cli|ADR-011]] (no agent tool change)

## Context

The owner wants Notion/Obsidian-like images and PDFs in notes (PRD-046 § 2). What exists: a vault
is a folder of Markdown files; the index, the API and the parity suite see `.md` files only; the
editor has an image block for a lone `![alt](url)` line that binds any URL to `<img src>`; the gate
(`server.rs`) gives UI routes a `Ui(role)` class, accepts JSON writes only (CSRF rule, 415
otherwise) and caps every body at 16 MiB; snapshots `git add -A` the vault; GitHub vaults count
trees (2 GiB, 200 000 files) and refuse `.gitattributes` filters (so no LFS). No route serves a
non-note file and no response carries a Content-Security-Policy.

## Decision

1. **Storage (owner M1a).** Uploads go to `attachments/` at the vault root, created on first upload.
   A vault with `content_roots` uses `attachments/` inside its first content root, so the app still
   writes only inside the roots (ADR-012; owner, PRD-046 Q1, 2026-12-09). Names are
   sanitized (PRD-046 § 6: NFC, control/format characters and `<>:"/\|?*#%[]()^` removed, spaces →
   `-`, no leading dot or dash, Windows reserved stems suffixed, stem ≤ 80 characters, extension
   lower-cased) and a taken name gets `-1`, `-2`, … (up to 999, then 409). Files are stored byte for
   byte (no EXIF/GPS stripping, owner Q6) and never overwritten, renamed or moved by the app; a
   note's rename or delete leaves them alone. A writer may **delete** one (owner Q5, 2026-12-09:
   `DELETE /api/attachments/{*path}`, § 3); on a GitHub vault it stays in the repository's history.
   No quota or upload rate limit beyond the per-file cap and § 7's tree cap (owner Q7).
2. **Links (owner M2a).** The app writes standard Markdown with a **path relative to the note**:
   `![](../attachments/photo.png)` from `projects/plan.md`. *Technical choice (the owner left
   note-relative vs vault-root to the planner):* only a note-relative path renders the same on
   GitHub, VS Code / Foam, Obsidian ("relative path" mode) and any CommonMark tool; a vault-root
   path without `/` breaks on GitHub for any note in a folder, and `/attachments/…` means the file
   system root to local tools. Sanitized names contain no space or parenthesis, so the link needs no
   escaping. The reader also renders Obsidian `![[target]]` embeds and `[[target]]` links.
   **Resolution** is one pure client function: a Markdown path relative to the note, else from the
   vault root, else the only attachment with that file name; an Obsidian target by exact vault path,
   else the only attachment with that file name (case-insensitive); several matches → unresolved.
   `http(s)` URLs pass through; `img src` takes `http:`, `https:` and relative paths only, and
   links keep `sanitizeLinkUrl`'s rules (`mailto:`, `tel:` too) — one function with an image mode
   (`inline-dom.ts`). The
   server's wikilink resolver, graph, backlinks and search are unchanged (no parity change).
3. **Routes**, all `Ui` class (`server.rs::need` `ui` list), on the `?vault=` the call names:
   - `POST /api/attachments?vault=&name=` — upload, role `write`, answers `201 { path, name, size, type }`;
   - `GET|HEAD /api/attachments/{*path}?vault=` — serve, role `read`;
   - `GET /api/attachments?vault=` — list `{ attachments: [{ path, size }], truncated }` (≤ 20 000), role `read`;
   - `DELETE /api/attachments/{*path}?vault=` — delete (owner Q5), role `write`, a JSON write like
     the others (`body: {}`): an indexed attachment, its folder resolving to itself, a regular file
     (never a symlink); answers `{ path, deleted: true }` and emits like an upload.
   *Technical choice:* the index records allowed-type files during its existing walk (same
   `IGNORED_DIRS`, content roots, no symlink followed, plus no dot segment), so list and serve use
   the watcher-maintained set instead of walking per request; `GET /api/notes` is unchanged. A
   served path may be anywhere in that set (Obsidian vaults keep images in any folder), not only
   `attachments/`. An upload calls `AppState::emit(vault, "attachment", path)`, which sends the
   vault event and schedules the snapshot like a note write.
4. **The one non-JSON write.** *Technical choice:* the upload body is the raw file with
   `Content-Type: application/octet-stream`, chosen over multipart and base64-in-JSON. The gate's
   CSRF rule becomes "JSON, or `application/octet-stream` on `POST /api/attachments` only".
   `application/octet-stream` is not a CORS-safelisted type, so a cross-site page cannot send it
   without a preflight the server never grants; `multipart/form-data` and `text/plain` are
   safelisted (an HTML form can send them), so they stay refused (415). The upload also refuses
   `Sec-Fetch-Site: cross-site` (403). Base64 in JSON would add a third to every file and force
   buffering.
5. **Serving safely (owner M5).** Only the 7 allowed types are ever served. The extension must be in
   the allowlist and the first bytes must match it (hand-written magic-byte checks for PNG, JPEG,
   GIF, WebP, AVIF `ftyp` brands, PDF `%PDF-`; SVG = optional UTF-8 BOM and whitespace, then
   `<?xml`, `<!--`, `<!DOCTYPE svg` or `<svg`, with an `svg` root element — an `<html>` / XHTML
   root is refused), on upload and again on serve (a hand-placed file is checked too); a mismatch
   is a 415. `Content-Type` is the sniffed type. Serving uses **one file handle**: open without
   following a symlink, check it is a regular file, sniff and stream from that same handle (no
   check-then-open gap like `vault.rs` `contained`). Every served file carries
   `X-Content-Type-Options: nosniff`, `Content-Disposition: inline; filename=…; filename*=UTF-8''…`,
   `Cross-Origin-Resource-Policy: same-origin`, `Cache-Control: private, no-cache` and an `ETag`
   (size + mtime; `If-None-Match` → 304). CSP:
   - every type except PDF (SVG included):
     `default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'self'; sandbox`. The app shows
     SVG through `<img>` only, where scripts never run; `sandbox` covers an SVG opened as a page.
   - PDF: `default-src 'none'; frame-ancestors 'self'`, **without `sandbox`** (*technical choice,
     decided 2026-12-08*): browsers' built-in PDF viewers refuse a sandboxed document (Chromium
     shows "blocked"), and CI cannot settle it (headless Chromium has no PDF viewer). A PDF is never
     parsed as HTML (`application/pdf` + `nosniff`), and Firefox runs PDF scripting in its own
     sandbox. CI asserts the headers and the file-card fallback; the owner checks the real viewers
     by hand (list on card A3).
6. **Upload path (owner M5: 25 MB).** *Technical choice:* the cap is 25 MiB (26 214 400 bytes, the
   unit of `BODY_LIMIT`). The route opts out of the router's `DefaultBodyLimit` and enforces its own
   cap: `Content-Length` over the cap → 413 before reading; then the body is streamed to a temp file
   `.fluffmind-<pid>-<seq>.tmp` in the target folder, counting bytes (over → 413), with a 30 s idle
   timeout (408); the temp file is removed on every error or a dropped connection. The type check
   runs on the first bytes. Then, under the vault's `write_lock` (so a snapshot never sees half a
   step), the server reserves the final name with `create_new` (O_EXCL; on a case-insensitive file
   system a case variant is a collision too) and renames the temp file onto it. Paths go through
   `join_relative`, no dot segment, `contained` (canonical ancestor inside the vault) and `writable`
   (content roots); a symlinked `attachments/` or final path is refused (409).
7. **Git (owner M5).** Attachments are committed as they are by the existing snapshot. No LFS;
   ADR-024's filter refusal stays; the 25 MiB cap keeps each upload under GitHub's 50 MB warning.
   *Technical choices:*
   - the snapshot's `status --porcelain` **and** `add -A` both exclude
     `:(exclude,glob)**/.fluffmind-*.tmp`, so a temp file streamed outside the write lock never
     makes the vault look dirty (an empty `commit` would exit 1) and is never committed;
   - **tree cap at upload time.** ADR-024's caps (2 GiB, 200 000 files) are checked only on
     upstream trees (before a clone, fast-forward or rebase: `snapshot.rs` `check_tree`,
     `github.rs` import), never on local commits; about 80 uploads of 25 MiB would push a local tree
     over 2 GiB, and the next sync of that vault would then refuse its own upstream. So on a GitHub
     vault an upload is refused (`507 { reason: "tree-limit" }`) when the tracked size of `HEAD`
     (`git ls-tree -r -l`, cached per vault, dropped after each snapshot commit) plus the files
     uploaded since plus the new file exceeds `MAX_TREE_BYTES`, or the file count would exceed
     `MAX_TREE_FILES`. Files placed by hand are not counted until committed.
8. **Remote servers (amends ADR-025).** `/api/attachments` is a `Ui` route, so RS1's device bearer
   reaches it on the remote like the note routes (`device_route` allows `Need::Ui`). The RS3 proxy
   allowlist gains `/api/attachments[/…]`: the upload is streamed with the same 25 MiB cap (above
   the proxy's 16 MiB body limit, for this route only), the answer keeps `Content-Type`,
   `Content-Disposition` and `ETag` (≤ 32 MiB as today), and the **local** binary sets its own
   `nosniff`, CSP and CORP headers on it instead of trusting the remote's.
9. **Out of the gate.** An agent token (`fm_agent_…`) is not a credential on these routes (it only
   authenticates `Need::Agent` routes), so it gets 401 like no credential; MCP tools and `/core/v1`
   do not change.

## Alternatives considered

| Alternative | Why rejected |
| ----------- | ------------ |
| Vault-root links (`attachments/x.png` or `/attachments/x.png`) | Break on GitHub for notes in folders, or point at the file system root in local tools (§ 2). |
| Attachments next to each note (`plan.assets/`) | Owner chose one `attachments/` folder (M1a). |
| Store files in SQLite or the data dir | Breaks files-first (ADR-001/021): a vault must stay a plain folder Git and Obsidian can read. |
| `multipart/form-data` upload | CORS-safelisted: a cross-site form could post it with the cookie (only `SameSite=Strict` would stop it); also needs a multipart parser. |
| Base64 in JSON | +33 % size, the whole file buffered in memory before the cap can be checked. |
| Trust the extension or the client's `Content-Type` | An HTML file named `photo.png` would be served as the browser guesses; magic bytes + `nosniff` decide instead. |
| Inline SVG or `<object>` for SVG | Runs scripts in the app's origin; `<img>` never does (owner M5). |
| A separate origin for user files (`files.<host>`) | The strongest isolation, but a second hostname to configure on every install (laptop, Coolify); `sandbox` CSP + `nosniff` + type allowlist give enough for these 7 types. |
| pdf.js in the app | A large dependency and a second renderer to patch; the owner chose the browser's viewer (M4a). |
| Git LFS on GitHub vaults | Owner M5 (no LFS in v1); ADR-024 refuses filter drivers. |
| Walk the vault on every list call | Slow on large vaults; the index walk and watcher already exist. |

## Consequences

- **Positive**: notes can hold screenshots and PDFs; vaults stay plain folders readable on GitHub
  and in Obsidian; one gate and one set of guards for notes and files; remote vaults get attachments
  through the same proxy.
- **Negative**: the app now writes binary files and serves user content from its own origin (the
  headers of § 5 are the defence); vaults and Git history grow (no LFS, no cleanup); a moved note's
  relative links break outside the app (PRD-046 Q2); a second write content type in the gate.
- **Constraint**: a new attachment route gets a `need` class and rows in `tests/solo_lock.rs` and
  `tests/team_mode.rs`; the served-file headers and the sniffed-type check have their own tests and
  must not be bypassed by a new route that answers vault files.

## References

- `crates/fluffmind-server/src/server.rs` (`need`, `gate`, `is_json`, `BODY_LIMIT`, `AppState::emit`),
  `vault.rs` (`join_relative`, `contained`, `writable`, `write_lock`), `index.rs` (`walk`,
  `IGNORED_DIRS`, `in_content_roots`), `snapshot.rs` (`git add -A`, `check_tree`), `fsio.rs`
- `packages/editor-blocks/src/components/ImageBlock.vue`, `mdast-to-blocks.ts`,
  `blocks-to-markdown.ts`, `apps/web/app/utils/shell.ts` (`resolveWikilink`)
- [[../board/epic-attachments|epic-attachments]] (slices A1a, A1b, A2–A4)
