---
title: "feat(editor): embed or link — convert a file line, /embed vault picker, /image and /media uploads"
status: done
priority: P1
updated: 2026-12-13
blocked_by: [media-3-drop-and-chips]
---

Shipped: PR #285 (merged 2026-12-12). Board status reconciled on 2026-12-13.

Epic: [[epic-media]] · PRD [[../../prd/PRD-048-media-rework|PRD-048]] § 6 (editor), § 10, § 12 ·
ADR [[../decisions/ADR-029-attachments-next-to-notes|ADR-029]] § 6 · Plan
[[../../plans/PLAN-048-media-rework|PLAN-048]] (MR4). Size L (owner, 2026-12-12: one card).
Before [[templates-3-slash-insert]] (both edit `slash-commands.ts`).

## What main has (checked 2026-12-12)

- `editor-blocks`: the image block (`![alt](p)`, Obsidian `![[t|alt|size]]` = `embed: true`, a
  PDF through `PdfEmbed.vue`, its alt / URL / decorative form shown only while focused or after
  "Edit": MR0) and the file block = attachment chip (`FileBlock.vue` + `AttachmentChip.vue`:
  `[t](p)`, `[[t]]`, `[[t|x]]`, `embed: true` there meaning the wikilink form; MR3).
- Block menu (⌘/ and the handle, `blockMenuCommands`): Edit (images), "Turn into" (only when
  `line-block.ts` `canConvert`, false for image and file blocks), Delete file (writer, local vault:
  `deletablePath`), Delete block. No context menu and no `⋯` on any block yet; the tree's is Reka
  `ContextMenu` (`VaultTreeItem.vue`, `RowMenuItems.vue`).
- Slash: `file` ("Image or file", upload, only when `canUpload`) and `image` (the empty URL image
  block). Uploads already write `![](attachments/x.png)` / `[x.pdf](attachments/x.pdf)` in the
  note's folder (MR1, MR3).
- Palette (`utils/palette.ts`): modes `all`, `notes`, `link`, `vaults`, `folder`, `template` (T2);
  group `attachments` in `all`. `GET /api/attachments` is read-only and relayed to remote vaults.
- A chip's text and target are edited in Markdown mode only (MR3, owner 2026-12-11, decision
  10a): this card ends that rule.

## Decisions (owner, 2026-12-12; PRD-048 § 12)

1. Chip "Edit" opens a focused form like the image's: link text and path fields, hidden on blur.
2. "Show as link" is hidden for a sized Obsidian embed (`![[x.png|300]]`): a conversion only ever
   changes the `!` (plus the file name filled into an empty link text).
3. The block `⋯` shows on hover or while the block is focused (desktop), always on touch widths.
4. The context menu ships as Reka's floating menu on touch too (long press); `⋯` is the touch
   path; the bottom sheet comes with [[menus-mobile-bottom-sheet]].
5. "Turn into" on a file line lists only the item that changes it ("Embed" on a link, "Link" on an
   embed).
6. `/embed` picker: files of the note's folder and its `attachments/` first, then the rest by path;
   fuzzy on name and path.

## Goal

A file line switches between embed (`![](x)`: image or PDF viewer in the page) and link (`[name](x)`:
chip) in one action, and the slash menu has `/embed`, `/image` and `/media`.

## Scope

- `DESIGN.md` first: the file block's context menu and `⋯` (Edit, Show as embed / Show as link,
  Open, Delete file for a writer), the chip's focused form, the `file` palette mode.
- `editor-blocks`: a pure `toggleEmbed(source)` adding or removing the leading `!` of
  `[text](path)` / `[[target]]` / `[[target|text]]` (a Markdown `![alt](p)` → `[alt](p)`; an empty
  text becomes the file name only when converting to link: `[x.pdf](p)`), with tests; nothing else
  in the line changes; refuses a sized `![[t|…|size]]` (decision 2).
- Menus: the image, PDF and chip blocks get a context menu (Reka `ContextMenu`, as the tree) and a
  `⋯` (decisions 3, 4), with Edit, Show as embed / Show as link, Open, Delete file (writer, local
  vault); the block handle's "Turn into" lists "Embed" or "Link" for a file line (decision 5).
- Chip Edit form (decision 1): link text and path, the image form's focus / blur rules; writes the
  line in the block's own form (Markdown link or wikilink). Writers only, in Rendered mode.
- Slash (`slash-commands.ts`, `filterSlashCommands`): `image` → upload, image types only (embed);
  `media` (was `file`, "Image or file") → upload, any allowed type (image → embed, other → link);
  `embed` → on a file link line converts it, on an empty line opens the palette in a new `file`
  mode (`utils/palette.ts`, `CommandPalette.vue`; order: decision 6) over the cached attachment
  list, and inserts `![](<note-relative path>)`. The empty URL image block leaves the slash menu
  (PRD-048 A4). Upload entries only where the host can upload (writer, local vault); `/embed`
  works on remote vaults (no upload). i18n keys `slash.image`, `slash.media`, `slash.embed` EN/FR.
- PRD-048 § 10 measured and written in the PRD, status `shipped`; epic acceptance; root and
  `apps/web/AGENTS.md`, `apps/docs/guide/attachments.md`, `CHANGELOG.md`.

## Out of scope

Note transclusion (`![[note]]`), a bottom sheet for menus ([[menus-mobile-bottom-sheet]]), file
writes on remote vaults ([[remote-servers-attachment-writes]]), new attachment types.

## Acceptance

- [ ] Chip → "Show as embed": the line gains `!` only and the PDF viewer (or card fallback) shows;
      back with "Show as link". Same for an image. A `![[x.png|300]]` has no "Show as link".
- [ ] Chip "Edit": change the link text and the path; the file holds the new line in the same form,
      nothing else changed; the form hides on blur.
- [ ] `/embed` on an empty line, type "diag", Enter: `![](../assets/diagram.png)` (note-relative)
      inserted and shown; `/embed` on `[x.pdf](attachments/x.pdf)` converts it.
- [ ] `/image` uploads only images (file chooser `accept`); `/media` with a PDF writes a chip line.
- [ ] Keyboard only: every item reachable (context menu key / Shift+F10, `⋯`, ⌘/); a reader sees
      Open only; a remote vault has no upload and no Delete file.
- [ ] `cda-design-loop` 375 / 768 / 1440 (see § Visual review); `pnpm lint`, `typecheck`, `test`
      green.

## Guard tests

- Vitest: `toggleEmbed` on the four forms both ways (byte-exact), the sized embed refused, slash
  filtering per role/remote, palette `file` mode order.
- Playwright (`e2e/parity/attachments.spec.ts`): convert a chip to an embed and back (note bytes on
  disk), chip Edit, `/embed` picker.

## Visual review

Owner (2026-12-11): the visual review (`cda-design-loop`) and an app-only conditional `test.skip`
are **decided per PR**, with no blanket waiver: if either cannot run, ask on that PR.
