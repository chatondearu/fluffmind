---
title: "feat(editor): inline PDF preview, links to attachments, attachments in the [[ picker"
status: in-review
priority: P1
updated: 2026-12-09
blocked_by: [attachments-2-editor-upload-images]
---

Epic: [[epic-attachments]] · PRD [[../../prd/PRD-046-attachments|PRD-046]] § 6 ·
ADR [[../decisions/ADR-026-vault-attachments|ADR-026]] § 2, 5 (PDF headers).

## Goal

PDFs show inline with the browser's viewer and open full size; `[[doc.pdf]]`, `[[photo.png]]` and
Markdown links to attachments open the file; the `[[` picker suggests attachments.

## Scope

- `DESIGN.md` first: `pdf-frame` (full content width, 4:3 up to 70vh, `md` radius, `hairline`,
  title bar with file name and "Open" `button-ghost`) and `attachment-card` (icon, name, size, "Open";
  used below 768px and when no inline viewer is available).
- A line that is only `![](….pdf)` or `![[….pdf]]` renders a PDF block: `<iframe>` (no `sandbox`
  attribute: it breaks the viewers; the safety is the response's headers) with `title` = file name,
  `src=/api/attachments/<path>?vault=<v>`; `attachment-card` below 768px or when
  `navigator.pdfViewerEnabled === false`. "Open" = new tab, `rel="noopener noreferrer"`. Source text
  kept byte for byte.
- **PDF headers are decided** (ADR-026 § 5): PDFs are served with
  `default-src 'none'; frame-ancestors 'self'` + `nosniff`, without `sandbox` (A1a). CI runs headless
  Chromium only, where `navigator.pdfViewerEnabled` is `false`: CI asserts the PDF response headers
  and that the `attachment-card` fallback shows. The native viewers are checked by hand (list below).
- Links: a wikilink `[[target]]` or `[[target|text]]` whose target has an allowed extension resolves
  with the attachment rules (not the note rules) and opens the file in a new tab; a Markdown link
  `[text](path)` to an allowed type that resolves in the vault does the same; unresolved → the
  `wikilink` unresolved style with no "Create note".
- Picker: the palette's `link` mode (`InlinePrompt.vue`) adds an "Attachments" group after notes
  (from the cached list), filtered by the same query; picking inserts `[[name]]`, or `[[path]]` when
  the name is not unique.
- Delete (owner, PRD-046 Q5): the `pdf-frame` title bar and the `attachment-card` get "Delete file"
  for a `write` role, the same confirm dialog and `DELETE attachmentApi(vault, path)` call as A2's
  image block.
- i18n EN/FR.

PR: [#226](https://github.com/chatondearu/fluffmind/pull/226).

## Acceptance

- [x] Desktop: `![[spec.pdf]]` shows the PDF inline, scrolls inside the frame, "Open" opens the full
      viewer in a new tab. Mobile width: `attachment-card` with "Open". (Frame, its request's
      headers and the card by `e2e/parity/attachments.spec.ts`; the real viewers are the owner check.)
- [x] `[[spec.pdf]]`, `[[photo.png]]` and `[spec](../attachments/spec.pdf)` open the file; a note
      link `[[Plan]]` still opens the note.
- [x] `[[` + "spe" lists `spec.pdf` under Attachments; picking it inserts `[[spec.pdf]]`.
- [x] A writer deletes a PDF from its frame or card after confirming; a `read` member has no
      "Delete file".
- [x] `pnpm lint`, `pnpm typecheck`, `pnpm test` green; `cda-design-loop` run (1440/768/375).
- [ ] Owner manual check (results written in the PR), on real desktop Chrome, Firefox and Safari:
  1. `![[spec.pdf]]` shows the PDF inside the page and scrolls inside its frame.
  2. "Open" shows the browser's full PDF viewer in a new tab.
  3. The address bar of that tab is `/api/attachments/…`, and the devtools response headers show
     `nosniff` and the PDF CSP.
  4. An SVG with `<script>` opened in a new tab shows the drawing and no alert.
  5. On a phone (or 375px width) the PDF is an `attachment-card` with "Open".

## Guard tests

- A wikilink `[[notes.md.pdf]]` / `[[x.html]]` (not allowed) never opens through the attachment
  route; `[[../../etc/passwd.pdf]]` → unresolved.
- An SVG opened through a link loads top-level with the CSP `sandbox` (Playwright: an embedded
  `<script>` sets no global, an `onload` handler does not run).
- The PDF frame's response is `application/pdf` + `nosniff` with `default-src 'none'` and
  `frame-ancestors 'self'` (Playwright asserts the headers of the frame's request); with
  `pdfViewerEnabled === false` (headless Chromium) the `attachment-card` shows instead of the frame.
- Picker: notes stay first; an attachment with the same name as a note is listed under Attachments
  only and inserts its extension.
