---
title: "feat(editor): drop files like an email — note-folder uploads and attachment chips"
status: in-progress
priority: P1
updated: 2026-12-11
github_issue: 260
blocked_by: [media-0-drop-guard-quiet-image, media-1-server-folder-uploads-file-moves]
---

Epic: [[epic-media]] · PRD [[../../prd/PRD-048-media-rework|PRD-048]] § 6 (editor) ·
ADR [[../decisions/ADR-029-attachments-next-to-notes|ADR-029]] § 1, 6 · Plan
[[../../plans/PLAN-048-media-rework|PLAN-048]] (MR3). Fixes the "unfinished" feel of
[[epic-attachments]] (every file an embed). The quiet image block and the drop guard are
[[media-0-drop-guard-quiet-image]].

## Goal

A writer drops or pastes files and sees them at once: an image inline, any other file as an
attachment chip; files land next to the note.

## Scope

- `DESIGN.md` first: `attachment-chip` (inline-flex row on a line of its own: 16px type icon,
  name `ui-medium`, size `caption` `slate`, `hairline` border, `md` radius, `xs`/`sm` padding,
  hover `surface`; the whole chip is a link, new tab, `noopener noreferrer`; unresolved → the
  `broken-embed` look).
- Uploads: the editor's files host (`NoteEditor.vue` `EditorFiles`, `useAttachTarget`) sends
  `folder=<note's folder>` (MR1); the inserted line is `![](attachments/x.png)` for an image type,
  `[x.pdf](attachments/x.pdf)` for any other (name = the stored file name), note-relative as
  today (`relativeLink`). Paste, drop, "Attach file" and the slash upload all use it.
- Chips: `mdast-to-blocks.ts` maps a paragraph that is **only** a link `[text](path)` or a wikilink
  `[[target]]` / `[[target|text]]` whose target has an allowed extension to a `file` block keeping
  its source text (`blocks-to-markdown.ts` writes it back byte for byte); the app renders it as an
  `AttachmentChip` resolved by `resolveAttachment` (name = link text, else file name; size from
  the cached list). A link inside a sentence is unchanged (A3).
- Keys on a focused chip are the image block's (owner, 2026-12-11): the `file` block registers its
  keyboard surface (arrow in), Enter adds a line below, ↑ / ↓ move to the neighbouring block,
  Backspace / Delete delete the block, ⌘/ opens the block menu. The file opens by click, or Tab to
  the link then Enter.
- The chip's block menu, until [[media-4-embed-link-modes]]: **"Delete file"** (writer, local
  vault, with confirm) and **"Delete block"** (owner, 2026-12-11).
- Until MR4, a chip's text or target is edited in **Markdown mode only**, not in Rendered mode
  (owner, 2026-12-11).
- i18n EN/FR; `apps/web/AGENTS.md` § Note page; `apps/docs/guide/attachments.md` (where files go,
  chips).

## Acceptance

- [ ] Drop `photo.png` and `Quote.pdf` on `clients/acme.md`: files in `clients/attachments/`,
      lines `![](attachments/photo.png)` and `[Quote.pdf](attachments/Quote.pdf)`; the image shows
      with no field visible, the PDF is a chip "Quote.pdf · <size>" that opens the file. Paste a
      screenshot: same as the image.
- [ ] A hand-written `[[spec.pdf]]` and `[spec](../files/spec.pdf)` alone on a line are chips; the
      same links inside a sentence stay inline links; save changes no byte.
- [ ] Keyboard only: arrow into a chip line; ⌘/ opens the block menu; Enter adds a line below;
      ↑ / ↓ reach the neighbouring block; Backspace / Delete delete the block; Tab then Enter on
      the link opens the file.
- [ ] A writer on a local vault sees "Delete file" (asks first) and "Delete block"; a reader and a
      remote vault never see "Delete file".
- [ ] `cda-design-loop` 375 / 768 / 1440, both themes (see § Visual review); `pnpm lint`,
      `typecheck`, `test` green.

## Guard tests

- Vitest (editor-blocks): chip mapping and round-trip for the four link forms, a sentence link not
  mapped.
- Playwright (`e2e/parity/attachments.spec.ts`): synthetic drop of an image and a PDF (lines on
  disk, chip); the keyboard path and the block menu above.

## Visual review

Owner (2026-12-11): the visual review (`cda-design-loop`) and an app-only conditional `test.skip`
are **decided per PR**, with no blanket waiver: if either cannot run, ask on that PR.

Known gap on the NixOS dev host: Playwright's downloaded Chromium cannot start
(`libglib-2.0.so.0` and `libgobject-2.0.so.0` not found), no other Chromium is installed and
`flake.nix` provides none, so the design-loop screenshots and `pnpm run test:parity` cannot run
there (`test:parity` itself was not tried). Fix: [[playwright-nixos-host]].
