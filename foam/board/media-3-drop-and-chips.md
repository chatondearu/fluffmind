---
title: "feat(editor): drop files like an email — note-folder uploads, attachment chips, no form at rest, no browser navigation"
status: backlog
priority: P1
updated: 2026-12-10
blocked_by: [media-1-server-folder-uploads-file-moves]
---

Epic: [[epic-media]] · PRD [[../../prd/PRD-048-media-rework|PRD-048]] § 6 (editor) ·
ADR [[../decisions/ADR-029-attachments-next-to-notes|ADR-029]] § 1, 6, 7 · Plan
[[../../plans/PLAN-048-media-rework|PLAN-048]] (MR3). Fixes the "unfinished" feel of
[[epic-attachments]] (A2's form always visible, every file an embed).

## Goal

A writer drops or pastes files and sees them at once: an image inline with no form, any other file
as an attachment chip; files land next to the note; a file dropped outside the editor does nothing.

## Scope

- `DESIGN.md` first: `attachment-chip` (inline-flex row on a line of its own: 16px type icon,
  name `ui-medium`, size `caption` `slate`, `hairline` border, `md` radius, `xs`/`sm` padding,
  hover `surface`; the whole chip is a link, new tab, `noopener noreferrer`; unresolved → the
  `broken-embed` look); the image block at rest (image only) and focused (alt, URL, decorative,
  "Edit").
- Uploads: the editor's files host (`NoteEditor.vue` `EditorFiles`, `useAttachTarget`) sends
  `folder=<note's folder>` (MR1); the inserted line is `![](attachments/x.png)` for an image type,
  `[x.pdf](attachments/x.pdf)` for any other (name = the stored file name), note-relative as
  today (`relativeLink`). Paste, drop, "Attach file" and the slash upload all use it.
- Chips: `mdast-to-blocks.ts` maps a paragraph that is **only** a link `[text](path)` or a wikilink
  `[[target]]` / `[[target|text]]` whose target has an allowed extension to a `file` block keeping
  its source text (`blocks-to-markdown.ts` writes it back byte for byte); the app renders it as an
  `AttachmentChip` resolved by `resolveAttachment` (name = link text, else file name; size from
  the cached list). A link inside a sentence is unchanged (A3).
- Image block at rest: `ImageBlock.vue` renders only the image (or `PdfEmbed` / `broken-embed`);
  the URL, alt and decorative fields show while the block has focus (`focusin` / `focusout` within
  the block) or after "Edit" (a context-menu / `⋯` item added here, used further by MR4), and hide
  on blur. A missing alt text is a hint in the focused form, never a form at rest. Read-only: no
  form, as today.
- Global drop guard: a window-level `dragover` + `drop` listener (layout or Nuxt plugin) calls
  `preventDefault()` when `dataTransfer.types` includes `Files` (never `stopPropagation`): the
  browser never opens a dropped file; `BlockEditor.vue`'s drop, the tree's row drag and the
  board's card drag keep working; a drop outside the editor is ignored silently.
- i18n EN/FR; `apps/web/AGENTS.md` § Note page; `apps/docs/guide/attachments.md` (where files go,
  chips).

## Acceptance

- [ ] Drop `photo.png` and `Quote.pdf` on `clients/acme.md`: files in `clients/attachments/`,
      lines `![](attachments/photo.png)` and `[Quote.pdf](attachments/Quote.pdf)`; the image shows
      with no field visible, the PDF is a chip "Quote.pdf · <size>" that opens the file.
- [ ] Click the image: alt / URL / decorative show; click elsewhere: they go. Paste a screenshot:
      same.
- [ ] A hand-written `[[spec.pdf]]` and `[spec](../files/spec.pdf)` alone on a line are chips; the
      same links inside a sentence stay inline links; save changes no byte.
- [ ] Dropping a file on the sidebar, the top bar or the empty page leaves the URL and the page as
      they were; dragging a tree row and a board card still work.
- [ ] `cda-design-loop` 375 / 768 / 1440, both themes; `pnpm lint`, `typecheck`, `test` green.

## Guard tests

- Vitest (editor-blocks): chip mapping and round-trip for the four link forms, a sentence link not
  mapped; image block form shown only when focused.
- Playwright (`e2e/parity/attachments.spec.ts`): synthetic drop of an image and a PDF (lines on
  disk, no visible field, chip); a drop on the sidebar keeps `page.url()`.
