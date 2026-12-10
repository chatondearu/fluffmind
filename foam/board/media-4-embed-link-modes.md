---
title: "feat(editor): embed or link — convert a file line, /embed vault picker, /image and /media uploads"
status: backlog
priority: P1
updated: 2026-12-10
blocked_by: [media-3-drop-and-chips]
---

Epic: [[epic-media]] · PRD [[../../prd/PRD-048-media-rework|PRD-048]] § 6 (editor), § 10 ·
ADR [[../decisions/ADR-029-attachments-next-to-notes|ADR-029]] § 6 · Plan
[[../../plans/PLAN-048-media-rework|PLAN-048]] (MR4).

## Goal

A file line switches between embed (`![](x)`: image or PDF viewer in the page) and link (`[name](x)`:
chip) in one action, and the slash menu has `/embed`, `/image` and `/media`.

## Scope

- `DESIGN.md` first: the file block's context menu and `⋯` (Edit, Show as embed / Show as link,
  Open, Delete file for a writer), the `file` palette mode.
- `editor-blocks`: a pure `toggleEmbed(source)` adding or removing the leading `!` of
  `[text](path)` / `[[target]]` / `[[target|text]]` (a Markdown `![alt](p)` → `[alt](p)`; an empty
  text becomes the file name only when converting to link: `[x.pdf](p)`), with tests; nothing else
  in the line changes.
- Menus: the image, PDF and chip blocks get a context menu (Reka `ContextMenu`, as the tree) and a
  `⋯`, both new here, with Edit (images and PDFs: MR0 put it in the block menu of ⌘/ and the
  handle), Show as embed / Show as link, Open, Delete file (writer, local vault); the block
  handle's "Turn into" lists "Embed" / "Link" for a file line.
- Slash (`slash-commands.ts`, `filterSlashCommands`): `image` → upload, image types only (embed);
  `media` (was `file`, "Image or file") → upload, any allowed type (image → embed, other → link);
  `embed` → on a file link line converts it, on an empty line opens the palette in a new `file`
  mode (`utils/palette.ts`, `CommandPalette.vue`) over the cached attachment list, and inserts
  `![](<note-relative path>)`. The empty URL image block leaves the slash menu (PRD-048 A4). Upload
  entries only where the host can upload (writer, local vault); `/embed` works on remote vaults
  (no upload).
- PRD-048 § 10 measured and written in the PRD, status `shipped`; epic acceptance; root and
  `apps/web/AGENTS.md`, `apps/docs/guide/attachments.md`, `CHANGELOG.md`.

## Acceptance

- [ ] Chip → "Show as embed": the line gains `!` only and the PDF viewer (or card fallback) shows;
      back with "Show as link". Same for an image.
- [ ] `/embed` on an empty line, type "diag", Enter: `![](../assets/diagram.png)` (note-relative)
      inserted and shown; `/embed` on `[x.pdf](attachments/x.pdf)` converts it.
- [ ] `/image` uploads only images (file chooser `accept`); `/media` with a PDF writes a chip line.
- [ ] Keyboard only: every item reachable; a reader sees Open only.
- [ ] `cda-design-loop` 375 / 768 / 1440; `pnpm lint`, `typecheck`, `test` green.

## Guard tests

- Vitest: `toggleEmbed` on the four forms both ways (byte-exact), slash filtering per role/remote,
  palette `file` mode.
- Playwright (`e2e/parity/attachments.spec.ts`): convert a chip to an embed and back (note bytes on
  disk), `/embed` picker.
