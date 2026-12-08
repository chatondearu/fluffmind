---
title: "feat(editor): inline PDF preview, links to attachments, attachments in the [[ picker"
status: backlog
priority: P1
updated: 2026-12-08
blocked_by: [attachments-2-editor-upload-images]
---

Epic: [[epic-attachments]] · PRD [[../../prd/PRD-046-attachments|PRD-046]] § 6 ·
ADR [[../decisions/ADR-026-vault-attachments|ADR-026]] § 2, 5 (PDF CSP check).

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
- **PDF CSP check:** load a served PDF top-level and in the iframe on Chromium, Firefox and WebKit
  (Playwright) with A1's headers. If a viewer refuses `sandbox`, PDFs alone drop it and keep
  `default-src 'none'; frame-ancestors 'self'` (server change + test), and ADR-026 § 5 records the
  result either way.
- Links: a wikilink `[[target]]` or `[[target|text]]` whose target has an allowed extension resolves
  with the attachment rules (not the note rules) and opens the file in a new tab; a Markdown link
  `[text](path)` to an allowed type that resolves in the vault does the same; unresolved → the
  `wikilink` unresolved style with no "Create note".
- Picker: the palette's `link` mode (`InlinePrompt.vue`) adds an "Attachments" group after notes
  (from the cached list), filtered by the same query; picking inserts `[[name]]`, or `[[path]]` when
  the name is not unique.
- i18n EN/FR.

## Acceptance

- [ ] Desktop: `![[spec.pdf]]` shows the PDF inline, scrolls inside the frame, "Open" opens the full
      viewer in a new tab. Mobile width: `attachment-card` with "Open".
- [ ] `[[spec.pdf]]`, `[[photo.png]]` and `[spec](../attachments/spec.pdf)` open the file; a note
      link `[[Plan]]` still opens the note.
- [ ] `[[` + "spe" lists `spec.pdf` under Attachments; picking it inserts `[[spec.pdf]]`.
- [ ] ADR-026 § 5 updated with the PDF CSP result per engine.
- [ ] `pnpm lint`, `pnpm typecheck`, `pnpm test` green; `cda-design-loop` run.

## Guard tests

- A wikilink `[[notes.md.pdf]]` / `[[x.html]]` (not allowed) never opens through the attachment
  route; `[[../../etc/passwd.pdf]]` → unresolved.
- An SVG opened through a link loads top-level with the CSP `sandbox` (Playwright: an embedded
  `<script>` sets no global, an `onload` handler does not run).
- The PDF iframe's document cannot reach `window.parent` script state (the response is
  `application/pdf` + `nosniff`; Playwright asserts the frame's content type).
- Picker: notes stay first; an attachment with the same name as a note is listed under Attachments
  only and inserts its extension.
