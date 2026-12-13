# PRD-048 — Media rework: files next to their notes, in the tree, embed or link, dropped like an email

- **Status**: shipped (MR4, 2026-12-12; approved 2026-12-10: owner requests § 2, assumptions § 9)
- **GitHub**: none (board: [[../foam/board/epic-media|epic-media]])
- **Date**: 2026-12-10
- **Tags**: #product #editor #ui #storage

## 1. Problem

Attachments shipped (PRD-046, A1a–A4) but feel unfinished:

- Every upload lands in one `attachments/` folder at the vault root, far from the note; links read
  `../../attachments/x.png`.
- Files are invisible in the file tree, so they cannot be moved or renamed from the app (PRD-047
  left them out).
- An image block shows its URL, alt text and "decorative" form to every writer, all the time
  (`ImageBlock.vue`): after a paste the page looks like a form.
- A dropped PDF always becomes a large inline viewer; there is no compact "file" form.
- A file dropped outside the editor (sidebar, top bar, empty space) makes the browser leave the
  app and open the file.

## 2. Owner requests (2026-12-10)

| # | Request |
| - | ------- |
| R1 | New uploads go to `<note's folder>/attachments/` (one `attachments/` per directory). Existing uploads in the root `attachments/` are **not migrated**. |
| R2 | `attachments/` folders are **shown in the file tree** so their content can be moved; a **vault setting** shows or hides special folders (the templates folder, `attachments/` folders). |
| R3 | Drag and drop "like an email": an image shows inline directly, **no visible form**; a PDF becomes an **attachment chip** (icon, name, size) written as a link `[name](path)`. |
| R4 | Two modes: **embed** `![](x)` rendered in the page (image inline, PDF in an embedded viewer) and **link** `[name](x)` shown as an attachment chip. Convert either way from the block menu, the `⋯`, or "Edit" in the context menu, and with `/embed` on an existing link. `/embed` alone opens a vault-file picker that inserts an embed; `/image` and `/media` upload a file (link mode by default for non-images). |
| R5 | The caption / alt-text form shows only when the block is focused, or from "Edit" in the context menu / `⋯`. |
| R6 | A file dropped anywhere in the app never makes the browser open it; only the editor accepts drops. |
| R7 | Supersedes ADR-026 § 1 (storage) with a new ADR: [[../foam/decisions/ADR-029-attachments-next-to-notes|ADR-029]]. |

## 3. Goals

- [ ] Paste, drop or upload into `projects/plan.md` → the file is `projects/attachments/<name>`,
      the note line is `![](attachments/<name>)` (image) or `[<name>](attachments/<name>)` (other).
- [ ] Attachment files and `attachments/` folders appear in the tree; a file moves (drag, Move to…),
      is renamed and deleted from its row, and every link to it still works (ADR-028).
- [ ] "Show special folders" (Settings → Vault) hides `attachments/` folders and the templates
      folder from the tree.
- [ ] A dropped image shows at once with no form; a dropped PDF is a chip; either converts to the
      other mode in one action, changing only the `!` (an empty link text gets the file name).
- [ ] No file drop anywhere in the app navigates away.

## 4. Non-goals

- Migrating or moving existing files of the root `attachments/` (R1); moving a note's files when the
  note moves alone (links are rewritten instead, ADR-028).
- Attachment writes (upload, move, delete) on a remote server's vault: still unrelayed
  ([[../foam/board/remote-servers-attachment-writes|remote-servers-attachment-writes]]); the
  controls stay hidden there.
- Dragging a tree file row into the editor to insert it; dragging files from the tree to the OS.
- New file types (still PRD-046 M5's seven), resizing, galleries, captions rendered under images,
  thumbnails in the tree.
- Inline chips inside a sentence: a link to a file inside text stays an inline link (A3).
- Multi-select in the tree (PRD-047 D5a).

## 5. Users & scenarios

| Persona | Scenario |
| ------- | -------- |
| Writer, desktop | Drags a screenshot and `Quote.pdf` from the desktop onto `clients/acme.md`: the image shows under the cursor's block with no form; the PDF is a chip "Quote.pdf · 312 KB". Both files are in `clients/attachments/`. |
| Writer | Clicks the image: the block is focused and shows alt text and "Edit"; clicks elsewhere: the form goes. |
| Writer | Right-clicks the chip → "Show as embed": the line becomes `![Quote.pdf](attachments/Quote.pdf)` and the PDF viewer shows. |
| Writer | Types `/embed`, picks `diagram.png` from the vault: `![](../assets/diagram.png)` is inserted. |
| Organiser | Drags `clients/attachments/Quote.pdf` to `archive/attachments/`; the chip in `acme.md` still opens it (link rewritten). |
| Minimalist | Turns off "Show special folders": the tree shows notes and folders only, as before. |
| Anyone | Drops a file on the sidebar by mistake: nothing happens, the app stays. |

## 6. Requirements

### Server (card [[../foam/board/media-1-server-folder-uploads-file-moves|MR1]], ADR-029 § 1–3)

- [ ] `POST /api/attachments?vault=&name=&folder=` writes into `<folder>/attachments/` (created when
      missing); `folder` empty = the vault root (first content root with `content_roots`); guards as
      ADR-026 § 6 plus the folder's: dot segment 400 `hidden`, outside the content roots 403/400 as
      writes today, symlinked component 409 `symlink`. Without `folder`: ADR-026's target.
- [ ] `PATCH /api/attachments/{*path}` `{ newPath }`: ADR-028's job, links rewritten, answer
      `{ path, links }`, refusals of ADR-028 § 6 plus `400 extension`; events `moved` then
      `attachment`; `Need::Ui(Write)`; rows in `tests/solo_lock.rs` and `tests/team_mode.rs`; a
      remote vault's call 405 (proxy).
- [ ] A folder move keeps working with nested `attachments/` folders (existing ADR-028 behaviour,
      one more test).

### SPA — tree (card [[../foam/board/media-2-tree-files|MR2]])

- [ ] File rows (type icon: image / PDF; name with the long-name fade of
      [[../foam/board/tree-long-names|tree-long-names]]; size in the tooltip) under their folder;
      folders holding only files show; alphabetical with notes (D3a).
- [ ] A file row click opens the file in a new tab; row menu (right-click, `⋯`, long press): Open,
      Copy link, then for writers Move to…, Rename… (the stem only: the extension is a fixed
      suffix, not editable; owner, 2026-12-11), Delete… (the A2 confirm); drag like a note row
      (desktop, fine pointer, writers).
- [ ] Settings → Vault: "Show special folders" (on by default), per vault, kept in the browser;
      off hides any folder named `attachments` and the templates folder (PRD-049) with their
      content, in the tree only.
- [ ] Refusals and toasts reuse `tree.refused.*` / `moveSummary`; `extension` gets its sentence.

### SPA — editor (cards [[../foam/board/media-0-drop-guard-quiet-image|MR0]], [[../foam/board/media-3-drop-and-chips|MR3]], [[../foam/board/media-4-embed-link-modes|MR4]])

- [ ] Uploads (paste, drop, "Attach file", slash) send `folder=` the note's folder and write
      `![](attachments/x.png)` for an image, `[x.pdf](attachments/x.pdf)` for any other type.
- [ ] **Attachment chip**: a line that is only `[text](path)` or `[[target]]` / `[[target|text]]`
      to a vault file with an allowed extension renders as a chip (type icon, name = link text or
      file name, size from the attachment list, opens in a new tab); source kept byte for byte.
- [ ] **No form at rest**: the image block shows only the image; its alt text, URL and decorative
      fields show when the block is focused or after "Edit" (block menu in MR0; context menu / `⋯`
      in MR4), and hide on blur. The block itself is focusable, so the keyboard reaches its fields,
      menu and "Edit". The A2 rule that an image needs alt text stays as a non-blocking hint in the
      focused form.
- [x] **Convert**: "Show as embed" / "Show as link" in the block's context menu, its `⋯` and the
      block handle's "Turn into" (`/embed` there); toggles the leading `!`, and converting to a
      link gives an empty text the file name (`![](p/x.pdf)` → `[x.pdf](p/x.pdf)`).
- [x] **Slash**: `/image` (upload, images only, embed), `/media` (upload, any allowed type; image →
      embed, other → link), `/embed` (on a link line: convert; on an empty line: the palette's file
      picker over `GET /api/attachments`, inserts `![](<note-relative path>)`). The old "Image or
      file" entry becomes `/media`; the empty URL image block leaves the slash menu (a remote image
      is still `![](https://…)` typed, and its URL is editable from "Edit").
- [ ] **Global drop guard**: a window-level `dragover` / `drop` handler cancels the default for
      `Files` drags that nothing else took, with a "no drop" cursor; the editor's drop and the
      tree's row drag keep working.
- [ ] i18n EN/FR; `DESIGN.md` first: `attachment-chip`, the block context menu items, the focused
      image form, the file tree row, "Show special folders".

### Non-functional

- [ ] Lossless: opening and saving a note with chips, embeds and converted lines changes only the
      converted `!` (plus the file name filled into an empty link text) (round-trip tests).
- [ ] A11y: the chip is a link with its name and size in its accessible name; "Edit" and the
      convert items reachable by keyboard; file rows in the tree follow the row rules (PRD-047).
- [ ] Remote vaults: no upload, move, rename or delete of files (hidden), chips and embeds render.

## 7. Related project memory

- ADR: [[../foam/decisions/ADR-029-attachments-next-to-notes|ADR-029]] (this PRD), supersedes
  [[../foam/decisions/ADR-026-vault-attachments|ADR-026]] § 1, amends
  [[../foam/decisions/ADR-028-link-rewrite-on-move|ADR-028]].
- PRDs: [[PRD-046-attachments|PRD-046]] (M1a superseded for new uploads), [[PRD-047-tree-move|PRD-047]]
  (§ 4 non-goal lifted), [[PRD-049-templates|PRD-049]] (templates folder = special folder).
- Cards: [[../foam/board/epic-attachments|epic-attachments]] (A1a–A4),
  [[../foam/board/remote-servers-attachment-writes|remote-servers-attachment-writes]].

## 8. What exists today (2026-12-10)

- Upload to the root `attachments/` only; links `../attachments/x`; every upload is an embed line.
- `ImageBlock.vue`: URL, alt and decorative fields always shown to writers (the "unfinished" feel);
  `PdfEmbed.vue` frame or `attachment-card` fallback; links to files open in a new tab (A3).
- Tree: notes and folders only; drag and drop of rows (M3); row menu (M2).
- No window-level drop guard: only `BlockEditor.vue`, the tree rows and the board handle drops.
- Board cards A1a–A4 are `in-review` (PRs #213, #220, #224, #226, #227 merged); they close on the
  owner's review. A3's manual PDF-viewer check is still the owner's.

## 9. Assumptions (planner, 2026-12-10; open to the owner's review, none blocks a card)

| # | Assumption |
| - | ---------- |
| A1 | "Note's folder" is the folder of the note the file is added to; a note at the root (or the first content root's top) keeps today's `attachments/` there. |
| A2 | "Show special folders" is a per-vault view setting kept in the browser (ADR-029 § 5), on by default (R2: shown so files can be moved). R2 says "vault setting": this one is **not shared** by the vault's members, unlike the templates folder (PRD-049, a vault entry field). |
| A3 | The chip is for a line that is only the link; inside a sentence a file link stays an inline link. Images get the chip in link mode too. |
| A4 | `/image` replaces the slash menu's empty URL image block; `/media` replaces "Image or file". |
| A5 | A note moved alone does not take its files; ADR-028 rewrites its links to them. |
| A6 | A file's rename keeps its extension (`400 extension` otherwise): the type was checked for it. **Owner, 2026-12-11:** in the app the rename field edits the stem only; the extension is not editable. |

## 10. Success metrics

- A dropped image is visible with no form open, and a dropped PDF is a chip, in one e2e run; the
  note's lines and the file paths on disk match § 3.
- Moving a file from the tree keeps every link to it resolving (the M3 drag test pattern).
- No navigation after a file drop on the sidebar, top bar and empty page (Playwright: URL unchanged).

**Measured (MR4, 2026-12-12)**, by the app-only browser tests that CI job `parity-ui` runs on every
PR (a red run blocks the merge):

| Metric | Measure | Test |
| ------ | ------- | ---- |
| Dropped image without a form, dropped PDF as a chip, lines and paths on disk | The image line has no `input`; the PDF is a chip linking `clients/attachments/Quote.pdf`; the note file equals the expected bytes (`![](attachments/photo.png)`, `[Quote.pdf](attachments/Quote.pdf)`) and both files are in `clients/attachments/` | MR3 test of `e2e/parity/attachments.spec.ts` |
| Embed ↔ link in one action, only the `!` changes | Chip → "Show as embed" → `⌘/` "Link": the note file equals the original bytes after each step, plus the `!` in between | MR4 test of `e2e/parity/attachments.spec.ts` |
| A moved file keeps its links | Drag a file row onto a folder: the file is there on disk, the note linking it is rewritten to the new path ("1 link updated in 1 note.") | MR2 test of `e2e/parity/tree-move.spec.ts` |
| No navigation after a file drop | Drop on the sidebar and the top bar: `dropEffect` `none`, URL unchanged | MR0 test of `e2e/parity/attachments.spec.ts` |

## 11. Implementation pointer

Plan: [[../plans/PLAN-048-media-rework|PLAN-048]]. Cards on [[../foam/board/epic-media|epic-media]]:
MR0 drop guard and quiet image block (no dependency) · MR1 server → MR2 tree · MR3 note-folder
uploads and chips (after MR0, MR1) → MR4 embed / link modes and slash.

## 12. Decisions for MR4 (owner, 2026-12-12)

| # | Decision |
| - | -------- |
| D1 | A chip's "Edit" opens a focused form like the image's (link text, path), hidden on blur; ends MR3's "Markdown mode only" rule (decision 10a). |
| D2 | "Show as link" is hidden for a sized Obsidian embed (`![[x.png\|300]]`): a conversion only changes the `!` (plus the file name filled into an empty link text). |
| D3 | The block `⋯` shows on hover or focus on desktop, always on touch widths. |
| D4 | The block context menu ships as a floating menu on touch too (long press); `⋯` is the touch path until the menus' bottom sheet. |
| D5 | "Turn into" on a file line lists only the item that changes it ("Embed" or "Link"). |
| D6 | `/embed` picker: the note's folder and its `attachments/` first, then by path; fuzzy on name and path. |
| D7 | MR4 stays one card, size L. |

## 13. Decisions for the deferred cards (owner, 2026-12-13, beta.7)

| # | Decision |
| - | -------- |
| D8 | [[../foam/board/media-6-split-pane-files\|media-6]]: a file sits in the right pane only next to a note on the left (the split stays a note-page feature); Alt-click on a file row, "Open to the right" in its menu, and Alt-click on an image or file embedded in a note open it there. Priority P2. |
| D9 | [[../foam/board/remote-servers-attachment-writes\|remote attachment writes]]: upload (with `folder=`), move / rename and delete relayed together; a remote advertises them with a new `/health` flag (`attachmentWrites: true`) stored like `relink`, writes stay hidden without it; a relayed upload ends after 30 s without a byte (as A1b), not 30 s in total. |
