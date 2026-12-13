# PRD-047 — Reorganise the file tree: context menu, drag and drop, links that follow

- **Status**: shipped (M1a–M3, 2026-12-09; metrics in § 10) · approved (owner decisions D1a–D5a, 2026-12-09: § 2; open questions Q1–Q5 answered by the owner, 2026-12-09: § 9)
- **GitHub**: none (board: [[../foam/board/epic-tree-move|epic-tree-move]])
- **Date**: 2026-12-09
- **Tags**: #product #ui #editor #storage

## Why a new PRD, not a PRD-044 amendment

PRD-044 is the redesign against the prototype (UI-1…UI-10, the prototype is its definition of
done). This feature is not in the prototype, changes server behaviour (vault-wide link rewrite,
new refusals, a `PUT` rule) with its own ADR ([[../foam/decisions/ADR-028-link-rewrite-on-move|ADR-028]]),
and ships as its own epic. PRD-044 records only the decision the backlog card
[[../foam/board/ui-redesign-tree-folder-actions|ui-redesign-tree-folder-actions]] asked for (its
decision 8 points here).

## 1. Problem

The file tree only opens notes and folders. Since UI-3, folders can no longer be created, renamed
or deleted from the UI (the prototype has no folder menu), and a note moves only by typing a new
path in "Rename…". Nothing can be dragged. Worse, every rename or move breaks the links that
pointed to the item: `[[folder/note]]` wikilinks, relative Markdown links, image and PDF embeds,
and the relative links inside a note moved to another depth (PRD-046 Q2 accepted that for v1).
Obsidian and Notion users reorganise by dragging and by a right-click menu, and expect links to
follow.

## 2. Owner decisions (2026-12-09, final)

| # | Decision |
| - | -------- |
| D1a | A **right-click context menu** on note and folder rows: Move to…, Rename, New note here / New folder here (folders), Open in split, Copy link, Delete (confirmed; a folder delete says how many notes go with it). It absorbs [[../foam/board/ui-redesign-tree-folder-actions|ui-redesign-tree-folder-actions]]. |
| D2a | On move or rename, **links are rewritten vault-wide**, like Obsidian's "Automatically update internal links": wikilinks with a path, relative Markdown links and image/PDF embeds pointing to the moved item (notes, folders, attachments), and the relative links inside the moved notes; **one snapshot/commit** for the whole operation. Lossless (#217, #218, #222): only the link text changes, every other byte stays; a link that resolves by its unique basename and still resolves after the move is not rewritten. |
| D3a | The tree stays **alphabetical**; dropping on a folder moves into it; dropping on the vault root moves to the root; no manual ordering. |
| D4a | A **name collision** at the destination is refused with a clear message (no auto-rename, no overwrite). |
| D5a | **One item at a time** (no multi-select). Also on **remote vaults** (`server~vault`) when the remote allows it, otherwise the actions are hidden there. |

## 3. Goals

- [ ] Every tree row (note or folder) has the D1a actions by right-click, by its `⋯` button
      (keyboard, touch) and by a long press on touch; read-only members see only the safe ones.
- [ ] A note or folder moves by drag and drop on desktop (onto a folder, or onto the vault root),
      by "Move to…" everywhere.
- [ ] After any move or rename, every link that resolved before still resolves to the same item,
      and no other byte of any file changed (ADR-028 § 2–4).
- [ ] One snapshot commit per move; open editors never overwrite a rewritten or moved note.
- [ ] Works on remote vaults with the remote's own checks (RS3 relay).

## 4. Non-goals (v1)

- Manual ordering, multi-select, moving several items at once (D3a, D5a).
- Moving between vaults (local or remote); drag from or to the OS file manager.
- An undo button: moving back rewrites the links back; history is in the snapshots.
- Showing attachments (or other files) as tree rows; moving one attachment alone (ADR-026 § 1:
  an attachment moves only with its folder). **Lifted 2026-12-10** by [[PRD-048-media-rework|PRD-048]]
  ([[../foam/decisions/ADR-029-attachments-next-to-notes|ADR-029]] § 3–4, cards MR1, MR2).
- Rewriting links in code, HTML, or notes outside the content roots (ADR-028 § 2). Frontmatter
  properties **are** rewritten (Q2 = B).
- A "links will be updated in N notes" confirmation (D2a: automatic) or a setting to turn it off.
- MCP / agent tools to move notes.
- Drag and drop on touch screens: a long press opens the menu instead (§ 6).

## 5. Users & scenarios

| Persona | Scenario |
| ------- | -------- |
| Solo writer (desktop) | Drags `meeting-notes` onto `archive/2026`; the 14 notes linking to it, and its embedded screenshots, still work; one commit "fluffmind snapshot" holds it. |
| Keyboard user | Tabs to a folder row, opens its `⋯`, "Move to…", types "arch", Enter; the move is announced in a live region. |
| Team member, `read` grant | Right-clicks a note: only Open in split and Copy link (and the other non-writing items); nothing can be dragged. |
| Owner on a phone | Long-presses a folder row: the same menu as a bottom sheet; "New note here". |
| Writer on a remote vault | Moves a note on `work~notes` from the laptop app; the remote rewrites its links and the other people's tabs follow. |
| Two windows | Window B has the moved note open with no edit: it reloads under its new path. With an unsaved edit: the save is refused (409), the text stays, the conflict message says why. |

## 6. Requirements

### Functional — server (cards M1a, M1b, ADR-028)

- [ ] `PATCH /api/notes/{id}` (`{ newId }` or `{ folder }`) and `PATCH /api/folders/{path}`
      (`{ newPath }`) rewrite links by ADR-028 § 2–3 and answer `links: { notes, links, skipped }`;
      `/core/v1` PATCH the same (one code path). A link written with a path must still resolve by
      exact path after the move; only bare names are exempt while they still resolve uniquely
      (ADR-028 § 2).
- [ ] Links in frontmatter properties are rewritten too (Q2 = B): wikilinks and relative paths in
      string values, list items included, patched in place in the YAML block as written (only the
      link text; key, quoting, indentation and comments kept; ADR-028 § 2–3).
- [ ] All or nothing under the vault lock; one commit; plan budget 15 s; folder cap 5 000 entries;
      a journal rolls an interrupted move forward at the next start (ADR-028 § 5–6).
- [ ] `/health` says `relink: true`; remote vaults in `/api/vaults` carry `server.relink` (Q1).
- [ ] Refusals with `{ error, reason }`: `exists` (409, D4a), `into-itself` (400), `hidden` (400,
      a dot segment), `too-large` (413), `too-slow` (503), `move-failed` (500), and on recursive
      folder delete `unknown-files` (409). Case-only renames work on case-insensitive file systems.
- [ ] `PUT /api/notes/{id}` with `expectedContentHash` on a missing note: `409 { reason: "gone" }`.
- [ ] Events: `moved` (`id`, `to`, `folder`) and `changed` per rewritten note; `/api/events`
      maps them to `reason: "moved"` (`path`, `to`) and `note-write`; RS4 relays `moved` with `to`.
- [ ] Pins follow (existing `pins_moved`, after success only).

### Functional — SPA (cards M2, M3)

- [ ] **One row menu** for notes and folders, shown three ways: right-click (Reka `ContextMenu`),
      the row's `⋯` button (folder rows get one; shown on hover and keyboard focus, always on
      touch), and a long press (500 ms) on touch. Items:
      - note: Open in new tab, Open in split, Copy link, Show Markdown, Pin / Unpin, then (writers)
        Move to…, Rename…, Delete…;
      - folder: (writers) New note here, New folder here, Move to…, Rename…, Delete…; a reader's
        folder row has no menu.
- [ ] **Move to…** opens the command palette in a `folder` mode: "Vault root" first, then every
      folder by path, filtered as typed; the item's own folder, itself and its descendants are not
      offered. Enter moves.
- [ ] **Rename…** edits the name only, in the same folder (Q3); a `/` in it shows "Use Move to…
      to change the folder". Notes and folders.
- [ ] **New note here / New folder here**: the existing create calls with the folder as prefix;
      the folder expands, the new note opens.
- [ ] **Delete…** (`FluffmindConfirmDialog`): a note says its path; a folder says "N notes and M
      files will be deleted" from the note list and the attachment list (`useAttachments`), and
      shows the server's `unknown-files` refusal as "This folder holds files FluffMind does not
      show. Remove them outside the app first."
- [x] **Drag and drop** (desktop, fine pointer only; M3: `composables/useTreeDrag.ts`): a note or folder row drags; a folder row and
      the vault root zone (the "Notes" header and the empty space under the tree) are drop targets,
      highlighted on hover; a folder under the pointer for 600 ms expands; the list scrolls near its
      edges; no drop on the item itself, its current folder, or its descendants (no highlight, the
      cursor says "not allowed"); Esc cancels. No drag for readers. The tree order stays
      alphabetical (D3a).
- [ ] **After a move or rename**: tabs, the split pane, the URL, recent and last notes, the expanded
      folders and the pins follow (`noteMoved` and a folder variant); a toast says "Moved to
      <folder>" plus "N links updated in M notes" when `links.notes > 0`, collateral rewrites
      included (Q5), and names skipped notes;
      the live region says the same.
- [ ] **Before a move**: open editors on the moved items flush their pending save; a failed flush
      stops the move with the editor's message.
- [ ] **Other windows**: a `moved` event renames their tabs and panes; a clean editor reloads on
      `changed`; a dirty one keeps its text and gets the 409 on save.
- [ ] **Refusals** read as sentences (EN, FR): `exists` "A note named <name> is already in
      <folder>", `into-itself`, `too-large`, `too-slow` ("Nothing was moved"), `gone`, remote
      `refusedMessage` (RS6).
- [ ] **Remote vaults**: the actions show where the vault's `role` is `write` or `owner` and the
      server is `online`; Move to…, Rename and drag also need `server.relink` (D5a, Q1).
- [ ] **Content roots**: in a vault with `content_roots`, "Vault root" (menu and drop zone) is the
      first content root (Q4).

### Non-functional

- [ ] Lossless: a corpus test (the 22-note `lossless-corpus` plus link cases) moves items and
      checks that each file differs from its original only in the planned link bytes.
- [ ] Security: the ADR-028 § 6 guards each have a test (dot segment, symlinked source and target
      folder, into-itself on a case-insensitive name, collision, case-only rename, cap). Ubuntu CI
      runs the case-insensitive cases through the case-fold override; the real macOS file system
      is a manual check written in the PR.
- [ ] Resolver drift: the SPA (`resolveWikilink`: any case, titles, first of several) and the index
      (exact, case-sensitive, unique basename) differ; a shared fixture table pins both, and the
      rewrite protects links either one resolves (ADR-028 § 2).
- [ ] A11y: every action reachable by keyboard through `⋯`; the menu is a Reka menu (roles,
      arrows, Esc returns focus); drop targets have a visible focus-like highlight; moves announced
      in a live region; 44 px touch targets; no hover-only control (PRD-044 audit).
- [ ] Every string through i18n (EN, FR); tokens only (`DESIGN.md`).
- [ ] Performance: a move in a 5 000-note vault answers in under 3 s on a laptop (measured by M1b).

## 7. Related project memory

- ADR: [[../foam/decisions/ADR-028-link-rewrite-on-move|ADR-028]] (this feature); amends
  [[../foam/decisions/ADR-026-vault-attachments|ADR-026]] § 1–2; builds on
  [[../foam/decisions/ADR-021-rust-core-single-binary|ADR-021]],
  [[../foam/decisions/ADR-025-remote-servers-local-proxy|ADR-025]].
- PRDs: [[PRD-044-ui-redesign|PRD-044]] (decision 8), [[PRD-046-attachments|PRD-046]] (Q2
  superseded by D2a), [[PRD-045-remote-servers|PRD-045]] (relay, RS6 refusals).
- Cards: [[../foam/board/lossless-blocks-save|lossless-blocks-save]],
  [[../foam/board/editor-callouts|editor-callouts]],
  [[../foam/board/ui-redesign-tree-folder-actions|ui-redesign-tree-folder-actions]] (superseded).
- Code: `apps/web/app/components/VaultTreeItem.vue`, `VaultSidebar.vue`,
  `components/shell/NoteMenu.vue`, `NoteDialogs.vue`, `CommandPalette.vue`,
  `composables/useShell.ts` (`noteMoved`), `useVaultTree.ts`, `useLeaveGuard.ts`,
  `utils/shell.ts` (`renameTab`), `utils/vault-tree.ts`; `crates/fluffmind-server/src/api.rs`
  (`rename_note`, `rename_folder`), `vault.rs`, `index.rs`, `parser.rs`, `prefs.rs`, `server.rs`.

## 8. What exists today (2026-12-09)

- Routes: `PATCH /api/notes/{id}`, `PATCH|DELETE /api/folders/{path}`, `POST /api/folders`,
  `POST /api/notes` (and the `/core/v1` twins), all `Need::Ui`, relayed to remote vaults (RS3).
  None rewrites links. Pins already follow (`pins_moved`, folder prefix aware).
- SPA: note rows have a `⋯` menu (`NoteMenu.vue`: new tab, split, copy link, Markdown, pin,
  rename by full path, delete); folder rows have none; `noteMoved` renames tabs for one note;
  no drag and drop in the tree; the board has its own card drag and drop.

## 9. Decisions on the open questions (owner, 2026-12-09)

Asked on 2026-12-09 with the planner's recommendation; the owner answered all five the same day.
None is open any more: the cards follow these answers unconditionally.

| # | Question | Recommendation | Owner (2026-12-09) |
| - | -------- | -------------- | ------------------ |
| Q1 | A remote server running a FluffMind older than M1b would move without rewriting links. What does the app do on its vaults? | A capability flag, and hide: `/health` gains `relink: true` (M1b); the local registry keeps it from its probe and `/api/vaults` gives `server.relink`; Move to…, Rename and drag are hidden on a remote vault without it (New here and Delete stay: they rewrite nothing). | **Yes.** |
| Q2 | Links in frontmatter properties (`up: "[[parent]]"`, which Obsidian updates since 1.4): rewrite them too? | No in v1 (the index does not read them either). | **B: yes, in v1.** Wikilinks and relative paths in string values, list items included, rewritten by a lossless in-place patch like `parser.rs::patch_yaml_block` (#217, #218): only the link text changes, YAML comments and quoting kept; frontmatter cases in M1b's fixtures and oracle (ADR-028 § 2–4). |
| Q3 | "Rename…" takes a full path today (so it also moves). Keep that, or name only with "Move to…" for the folder? | Name only (Obsidian, Notion); a `/` typed says "Use Move to…". | **Yes.** |
| Q4 | In a vault with `content_roots` (e.g. only `docs/`), what is "Vault root" in Move to… and the root drop zone? | The first content root (as PRD-046 Q1 did for `attachments/`): the vault root itself is outside the writable area (ADR-012). | **Yes.** |
| Q5 | The result toast: "N links updated in M notes", collateral rewrites (bare links to another note made ambiguous) included? | Yes: every link the move changed is counted. | **Yes.** |
| Q6 | (2026-12-13, beta.7) `[[note#Heading]]` / `[[note#^block]]` resolve? | Keep the full target in the parse, cut at the first `#` at resolve (index `Resolver` and the SPA's `resolveWikilink`); a click opens the note at its top (scrolling to the heading is a later card); the difference with the recorded Node answers is listed in the parity README. | **Yes** ([[../foam/board/wikilink-heading-targets\|card]]). |
| Q7 | (2026-12-13, beta.7) The M2 browser checks left ([[../foam/board/tree-move-2b-remote-e2e\|card]])? | The no-`relink` case stays unit-tested only; an exact-pinned `@axe-core/playwright` scans the row menu, Move to…, Rename…, Delete… at 375 / 1440 in both themes; the card runs after the remote attachment writes and checks remote file rows' write items. | **Yes.** |

## 10. Success metrics

- No newly unresolved link: after a move or rename, every link that resolved before (by the index
  or by the SPA) still resolves to the same item, on the e2e fixture vault and on a copy of the
  owner's vault.
- The lossless corpus test: every byte outside planned link targets identical.
- One commit per move in the snapshot log (e2e on a `git = "commit"` vault).
- Every D1a action done by keyboard only and on a 375 px touch layout (M2 design loop).

Measured (M3, 2026-12-09):

| Metric | Result | How |
| ------ | ------ | --- |
| No newly unresolved link | Met on the fixtures and the e2e vault: every rewritten link finds its item after the move by both resolvers (a note whose rewrite would lose its item is left as it was and named, `lost-item`); a linking note and an embedded image checked in a browser. **Not measured** on a copy of the owner's vault (no access from CI or a worker): owner check. | `tests/move_links.rs`; `e2e/parity/tree-move.spec.ts` (M3 drag test: the linking note's bytes read from disk, the image's `naturalWidth`) |
| Lossless corpus | Met: the 22-note corpus plus link cases differ only in the planned link bytes. | `move_links.rs::the_lossless_corpus_and_link_cases_change_in_their_planned_bytes_only` |
| One commit per move | Met: a drag on a `git = "commit"` vault gives one commit holding the moved file and the rewritten note (`git show --no-renames`: `dd/b.md`, `drop/b.md`, `linker.md`). | M3 drag test; `move_links.rs::one_snapshot_commit_holds_the_move_and_the_rewrites` |
| Keyboard only, 375 px touch | Met: Move to… by keyboard (M2 test); at 375 px no row is draggable and a long press opens the row menu (M3 test); design loop at 375 / 1440, both themes. | `tree-move.spec.ts` |
| A move in a 5 000-note vault < 3 s | Met (debug build, laptop). | `move_links.rs::a_move_in_a_5000_note_vault_takes_under_3_s` (`--ignored`) |

## 11. Implementation pointer

No plan file: four cards on [[../foam/board/epic-tree-move|epic-tree-move]], in order M1a (server
guards, live bug fixes) → M1b (link rewrite, transaction, journal) → M2 (menu and dialogs) → M3
(drag and drop, e2e, docs). Follow-up outside the epic:
[[../foam/board/wikilink-heading-targets|wikilink-heading-targets]].
