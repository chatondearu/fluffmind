---
title: "epic: UI/UX redesign — Notion look, Obsidian navigation, for Markdown vaults"
status: backlog
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r4a-spa-front-door]
---

PRD: [[../prd/PRD-044-ui-redesign|PRD-044]] (§ Decisions, 2026-12-07) · Design system: root `DESIGN.md` · Prototype: `prototypes/ui-redesign/` (temporary) · Parity suite: `e2e/parity/` ([[ui-redesign-0-parity-suite]]) · Sibling epic: [[epic-rust-core]]

## Goal

One calm, accessible UI for opening, editing and browsing Markdown vaults (Foam project vaults, agent memory): Notion's visual language and editor, Obsidian's navigation (file explorer, tabs, quick switcher, graph, backlinks), the same shell for a solo laptop and a VPS team.

## Timing

Starts after Rust-core **R4a** (the UI becomes an SPA served by the binary), so the auth middleware, session composable, WebSocket and server-rendered note HTML are not redone twice. Slices with auth screens also wait for their Rust slice (R4b lock, R5a team, R6 tokens). The prototype is reviewed by the owner before UI-1 starts: **validated by the owner on 2026-12-07**, after the layout fixes of #171.

## Slices, in order

Sizes: S ≤ 1 day, M 2–5 days, L 1–2 weeks.

| # | Card | Size | Blocked by |
| - | ---- | ---- | ---------- |
| UI-0 | [[ui-redesign-0-parity-suite]] | M | — |
| UI-1 | [[ui-redesign-1-tokens]] | M | R4a, UI-0 |
| UI-2 | [[ui-redesign-2-components]] | M | UI-1 |
| UI-3 | [[ui-redesign-3-app-shell]] | L | UI-2, R5c ([[rust-core-user-prefs]]) |
| UI-4 | [[ui-redesign-4-command-palette]] | M | UI-3 + owner checkpoint 1 |
| UI-5 | [[ui-redesign-5-note-page]] | L | UI-3 + owner checkpoint 1 |
| UI-6 | [[ui-redesign-6-graph]] | M | UI-3 + owner checkpoint 1 |
| UI-7 | [[ui-redesign-7-boards]] | S | UI-3 + owner checkpoint 1, owner checkpoint 2 |
| UI-8 | [[ui-redesign-8-lock-onboarding]] | M | UI-3, R4b, owner checkpoint 2 |
| UI-9 | [[ui-redesign-9-settings-team]] | L | UI-3, R5a, R6, owner checkpoint 2 |
| UI-10 | [[ui-redesign-10-cleanup]] | S | UI-1…UI-9 |

Every UI-n card is blocked by UI-0: the parity suite exists, and passes on the prototype, before any app work starts. UI-4…UI-6 can run in parallel once UI-3 and owner checkpoint 1 are done. Rule from PLAN-043: UI work runs alongside Rust slices and targets the API contract shared by both stacks.

## Owner checkpoints (owner decision, 2026-12-07)

The next card does not start until the owner has seen a demo of the running app and written "OK" (PR comment or this file):

1. **After UI-3** (shell and navigation): demo of the app shell next to the prototype, the UI-3 parity tests green on the `app` target. Blocks UI-4…UI-9.
2. **After UI-6** (editor and graph: UI-4, UI-5, UI-6 merged): demo of the note page, palette and graph next to the prototype, their parity tests green on `app`. Blocks UI-7…UI-9.
3. **UI-10**: the whole parity suite green on the `app` target (`pnpm run test:parity`, no `fixme` left, every screen required) **and** the owner signs off on parity.

| Checkpoint | Demo | Owner OK |
| ---------- | ---- | -------- |
| 1 — after UI-3 | UI-3 app shell next to the prototype (#188) | OK, owner 2026-12-08 ("démo UI-3 ok") |
| 2 — after UI-6 | UI-4, UI-5 and UI-6 (palette, note page, graph) next to the prototype | OK, owner 2026-12-08 ("demo 2 ok") |
| 3 — UI-10 sign-off | — | — |

## Parity suite (UI-0)

`e2e/parity/` (Playwright, Chromium) has **one test per checklist item below**; the item's id (`shell.tabs`, …) is the test id. The suite runs against two targets: `prototype` (must always pass) and `app` (the running SPA, from R4a). `e2e/parity/status.json` maps each item to its card and a `done` flag: an item is `fixme` on `app` until its card sets `done: true`, and then its test must pass. Screens are compared with the prototype at 375 / 768 / 1440 (baselines in `e2e/parity/__screenshots__/`); a screen's comparison is reported until its card is done, then required. Details: `e2e/parity/README.md`.

## No silent deferral

- A UI card ticks a checklist item only when it sets that item `done: true` in `status.json` and the item's parity test passes on `app` in the same PR. The ticked line already names its test id; `meta` tests in the suite fail if a ticked item is not `done` or the other way round.
- Anything a UI card does not ship (a prototype behaviour, a state, a width, a string) gets **a new card linked from this epic** (§ Deferred work) in the same PR. Review blocks a PR that drops or weakens scope without such a card.

## Deferred work

Cards created by UI slices for work they did not ship.

- [[ui-redesign-settings-touch-targets]] (from the UI-9 design loop): Settings controls under the 44px touch target below 768px (prototype, app and baselines).
- [[ui-redesign-editor-strings-i18n]] (from UI-1): `packages/editor-blocks` strings (slash menu, block placeholders, toolbars) through i18n; with UI-5.
- [[ui-redesign-parity-team-instance]] (from UI-1): team-shape app instance in `parity-ui` (Archive read-only grant); before the first team-shape item is done (UI-3).
- [[ui-redesign-shell-footer-lock-test]] (from UI-3): the footer ships in UI-3, its test `shell.footer` needs a PIN-locked app instance and UI-8's lock card, so the item moved to UI-8. **Done in UI-8** (projects `app-pin`, `app-password`; `palette.commands` part `pin`).
- [[ui-redesign-onboarding-git-clone]] (from UI-8): the onboarding's "Git remote" card is shown disabled ("not available yet"): the binary cannot clone a repository. Existing folder and new empty folder ship.
- [[ui-redesign-onboarding-default-vault]] (after UI-8, from [[rust-core-default-vault]]): a fresh install starts with vault `notes` and `/` opens it; a dismissible welcome banner shows it and how to rename it or add another (PRD-044 decision 9, 2026-12-13; ready, beta.7).
- From UI-8, for UI-9 (`settings.security-solo`): the lock page types a PIN in 6 one-digit fields, while `fluffmind set-pin` (PRD-043) and the prototype's "Change…" dialog ("New PIN (6+ digits)") take 6 or more; a longer PIN is pasted whole. The Change dialog should say so, or PINs become exactly 6 digits (owner decision). **Done in UI-9**: PINs stay 6+ digits; `set-pin` and Settings → Security write `[auth] pin_length`, and the lock page renders that many fields (6 to 12; a longer or older PIN shows 6 and is pasted whole).
- From UI-9 (`settings.team-invites`, owner decision 2026-12-08): the binary keeps invitation links hashed, so a pending row has Revoke but no "Copy link"; the link is copied in the Invite people dialog, when it is created (prototype gap in the test).
- [[ui-redesign-vault-menu-agents-hint]] (from UI-3): the "agents" hint of `shell.vault-menu` needs the vault list to say which vaults have agent access; with UI-9.
- [[ui-redesign-tree-folder-actions]] (from UI-3): folder create / rename / delete in the tree (the old sidebar had them, the prototype has none); owner decision first. **Superseded** (owner D1a, 2026-12-09, PRD-044 decision 8) by [[epic-tree-move]]: one row menu (right-click, `⋯`, long press) for notes and folders, drag and drop, links rewritten on move (PRD-047, ADR-028).
- Found in UI-3, for UI-5 (`note.editing-keys`): the editor keeps Tab inside a note (the title and every block take it), so keyboard users cannot Tab out of a note body; the shell is reachable before it (skip link, sidebar, top bar). **Done in UI-5**: Tab only indents a list item that can indent, otherwise focus moves on.
- From UI-5: nothing of the note page's prototype reference is left out. The rail's local graph ships with the note page (depth 1, `utils/note-rail.ts`); `graph.local` stays UI-6's item (its test opens the global graph from it). The rail lists backlinks sorted by title (the core's order, as Node did), the prototype in its data order.
- Left to their owning cards, not new work: "Add vault…" (vault menu and palette) opens `/onboarding` (UI-8), "Vault settings" `/settings/vault` (UI-9) and the palette's "Invite people…" `/settings/team` (UI-9, which opens its invite dialog there), the bottom bar's view switch comes with `note.view-toggle` (UI-5), the rail's tabs with `note.rail-tabs` (UI-5). The sidebar's Search row opens the command palette since UI-4.
- From UI-7: nothing of the board's prototype reference is left out. The mobile caption says "bottom bar" where the prototype's says "top bar" (the card's own rule); the app also edits the board (Add card, Add column, card menu, drag and drop), which the prototype only mocks.
- [[markdown-source-view]] (after UI-5 and UI-7, owner request 2026-12-12, prototype PR #270, ADR-030): Markdown mode of notes and boards becomes a CodeMirror 6 source view (highlighting, line numbers, current line, frontmatter fold, `⌘F`), filling the pane. Its deferred extras (owner 9a): [[markdown-source-wikilink-autocomplete]] (`[[` in the source) and [[markdown-source-wikilink-click]] (`⌘`-click opens a link). Owner addition the same day (1c, 2b): [[code-block-highlighting]] colours fenced code blocks in Blocks mode with the same highlighter (unfocused only, line numbers from 2 lines at ≥ 768px); a real per-block code editor is [[code-block-editor]] (backlog).
- [[ui-redesign-inline-tags]] (from UI-6): the prototype's tags include `#tags` written in note bodies; the app's (sidebar, palette, tag view, graph Tag filter and colours) are frontmatter tags only, until the core reports body tags.
- From UI-6: the graph's prototype reference changed (owner-approved through the orchestrator, 2026-12-08): its layout now places notes sorted by id, as the core lists them, so the app draws the same picture (ADR-023); the three `graph-*.png` baselines were re-rendered. Nothing else of the graph is left out.
- [[graph-layout-timing-test-flake]] (after UI-6, maintainer request 2026-12-13): the 5 000-note layout timing test (`utils/graph-layout.test.ts`, 2 s wall-time bound) fails on a loaded host; make it reliable while still catching a 5× slowdown (review: owner picked (a), CPU time, 2026-12-13).
- From UI-4: the `palette` screen (the palette over the note page) moved to UI-5 with the note page it shows; `palette.modes` moved to UI-5 (its test's link part types `/link` in UI-5's editor; the vault mode and the `[[` picker ship in UI-4); the positive "Lock now when a lock is set" check of `palette.commands` waits for the PIN instance of [[ui-redesign-shell-footer-lock-test]]; the palette's bottom sheet above the on-screen keyboard is checked on a real iPhone and Android phone at owner checkpoint 2 (the worker had no device).
- [[parity-settings-baselines]] (after #337, owner decision Modules1b 2026-12-14): Settings lists "Modules" for admins and the solo owner in the app and the prototype; the `settings-agents` / `settings-team` baselines predate it and pass only inside `maxDiffPixelRatio` 0.01: re-render them in CI.

## Definition of done for every slice

- [ ] Its routes match the **prototype screens named in its card** (`prototypes/ui-redesign/`, opened locally): same layout, content, states and interactions, with the real data.
- [ ] Its routes pass `cda-design-loop` at **375 / 768 / 1440** against the root `DESIGN.md` (the loop's default path) **and side by side with the same prototype screen at the same widths**: PASS or PASS_WITH_NITS, both sets of screenshots in the PR, every difference listed (fixed, or accepted by the owner). SKIP_VISUAL does not count as done.
- [ ] The parity items it owns (below) are ticked in this file in the same PR, each with `done: true` in `e2e/parity/status.json` and its parity test (named by the item's id) green on the `app` target; its screens in `status.json` are `done` and their screenshot comparison passes.
- [ ] Nothing deferred silently: anything not shipped has a new card linked from § Deferred work (review blocks otherwise).
- [ ] A11y: keyboard-only walk-through of the slice's flows, visible focus everywhere, no axe-core serious/critical issue on its routes, both themes.
- [ ] No new hex colour or arbitrary `bg-[…]`/`text-[…]` in `apps/web` or `packages/editor-blocks` (tokens only); the token lint rule from UI-1 passes.
- [ ] i18n: every string the slice adds or touches is in the EN and FR message files, none hard-coded; its routes checked in both locales.
- [ ] `pnpm lint`, `pnpm typecheck`, the SPA build and the existing tests green.

## Definition of done = prototype parity

Owner, 2026-12-07: if we go with the prototype, the shipped UI goes **all the way** to it. Every screen, menu, interaction and state of `prototypes/ui-redesign/` is listed here with the card that ships it. Nothing in the prototype is without an owning card; a slice ticks its items when it merges. The prototype folder stays until UI-10, and UI-10 deletes it only when every box is ticked and the owner signs off. Content-position issues the owner reports on the prototype are fixed in the prototype first, then carried by the owning card.

Not in scope of parity: the dashed "Prototype controls" panel (review tool only) and the fake data in `data.js`.

### Mobile rule

Owner, 2026-12-07: **on mobile (< 768px), primary controls go at the bottom, near the thumbs** (root `DESIGN.md` § Responsive → Mobile: controls at the bottom). Owner decision the same day ("mobile tout en bas"): **all** of them, the command palette and quick switcher included. The prototype applies it at 375px (desktop unchanged) and the parity tests assert it on the prototype target; each owning card ships it on the app:

- Bottom bar: ☰ "Open sidebar", the view switch and the note `⋯` menu sit in a bar at the bottom; the top keeps only the title (`shell.mobile`) → UI-3
- Mobile drawer: Search, New note, Today's note, Graph rows and the vault switcher sit at the bottom of the drawer, under the tree (`shell.mobile`) → UI-3
- Command palette and quick switcher open as a bottom sheet, input at the bottom under the results (`palette.mobile`) → UI-4
- Rendered / Markdown switch visible on mobile, in the bottom bar (`note.view-toggle`) → UI-5; same for the board's Board / Markdown switch (`board.toggle`) → UI-7
- Settings: the section strip sits at the bottom (`settings.layout`), the Team tabs at the bottom of the section (`settings.mobile`) → UI-9
- Settings: "Invite people" and "Create token" sit under their table, at the bottom of the section (`settings.mobile`) → UI-9

Also at the bottom: graph filters (below the graph) and zoom buttons (bottom-right) (`graph.mobile`), toasts (above the bottom bar), lock / onboarding primary buttons (end of the form). The prototype moves these controls with CSS `order` only, so its DOM keeps the desktop order; the app renders them in visual order (focus order follows what you see).

### Foundations

- [x] `found.theme-tokens` Light and dark tokens (`tokens.css` values), no flash of the wrong theme on load → UI-1
- [x] `found.system-theme` System / Light / Dark follows the OS when "System" → UI-1
- [x] `found.icons` Lucide line icons (UnoCSS `preset-icons`, PRD-044 decision 6) everywhere instead of Unicode glyphs (search, plus, settings, chevrons, file, folder, graph, panels, split, lock, sun/moon, tag, ×, ⋯, menu, calendar, board, grip, code, users, key, star, check, link, copy, git, trash) → UI-1
- [x] `found.font` Inter (prototype falls back to the system font) and the type scale of the brief → UI-1
- [x] `found.i18n` Every UI string from the EN / FR message files (English default; the prototype is English only, French is added on top) → UI-1 (setup), each slice for its screens
- [x] `found.buttons` Buttons primary / secondary / ghost / danger / danger-fill, icon buttons with labels → UI-9 (components: UI-2)
- [x] `found.fields` Text fields, selects, radio groups, checkboxes with label, help and error text → UI-8 (components: UI-2)
- [x] `found.segmented-tabs` Segmented control (`aria-pressed`) and underline tabs (ARIA tabs) → UI-5 (components: UI-2)
- [x] `found.menus` Menus: keyboard arrows, Esc returns focus to the trigger, outside click closes, opens above when no room below → UI-3 (components: UI-2)
- [x] `found.dialog` Modal dialog (native-dialog behaviour: focus inside, Esc, backdrop, focus back to the trigger), Enter submits the primary action → UI-3 (components: UI-2)
- [x] `found.toasts` Toasts at the bottom centre, `role="status"`, auto-dismiss; "Copied: …" after every copy button → UI-3 (components: UI-2)
- [x] `found.secret` Secret/endpoint box with a copy button → UI-9 (components: UI-2)

The seven `found.*` items above test the components on the screens that use them (sidebar menus, Rename dialog, note top bar, onboarding form, graph filters, settings Agents/Vault), so each one is ticked by the card that ships its screen, not by UI-2 (orchestrator decision on the UI-2 scope ask, 2026-12-07). UI-2 ships the components and a dev-only demo route (`/dev/components`).

### App shell

- [x] `shell.a11y` Skip link, landmarks (`nav` sidebar, `main`, `aside` rail), route changes announced → UI-3
- [x] `shell.vault-button` Sidebar head: vault button (letter avatar in a tag tint, name, chevron) → UI-3
- [x] `shell.vault-menu` Vault menu: "Vaults" heading, one row per vault with ✓ on the current one, read-only / role / "agents" hints, "Add vault…" (solo owner, admins), "Vault settings"; switching keeps the last note per vault → UI-3
- [x] `shell.sidebar-rows` Sidebar rows: Search (`⌘K` hint), New note (hidden on read-only vaults), Today's note, Graph (current state when on the graph) → UI-3
- [x] `shell.pinned` Pinned section, pins stored per user (PRD-044 decision 4) → UI-3
- [x] `shell.tree` Notes section: "+" button, file tree with folder rows (chevron + folder icon, `aria-expanded`), note rows (file or board icon, `aria-current`), indentation per level, expanded state remembered, the path to the current note auto-expanded → UI-3
- [x] `shell.row-menu` Row `⋯` menu visible on hover **and** keyboard focus: Open in new tab, Open to the right, Copy link, Show Markdown, Rename… (dialog, refuses an existing path), Delete… (confirm dialog, danger) → UI-3
- [x] `shell.tags` Tags section: coloured dot, name, count; current tag highlighted → UI-3
- [x] `shell.footer` Sidebar footer: Settings, Light/Dark theme toggle, Lock (only when a lock is set), Git snapshot status with dot → UI-8 (built in UI-3; its test signs in on the PIN lock page of UI-8, see § Deferred work)
- [x] `shell.topbar` Top bar (the bottom bar on mobile, `shell.mobile`): sidebar toggle (`⌘\`, hides the sidebar), tab strip, note `⋯` menu (same items as the row menu) → UI-3
- [x] `shell.tabs` Tabs: one per open note, current highlighted, close button per tab, `⌘`/`Ctrl`-click opens a new tab, kept per vault in localStorage (PRD-044 decision 5) → UI-3
- [x] `shell.split` Split: button, `Alt`-click and "Open to the right"; the right pane has its own header and a close button; links clicked in the right pane open there; one note is never open in both panes → UI-3
- [x] `shell.pane-header` Pane header: breadcrumb `vault / folders / note`, Read-only badge → UI-3
- [x] `shell.mobile` Mobile (< 768px): a bottom bar holds ☰, the view switch and the note `⋯`; ☰ opens the sidebar as a drawer with a scrim, its Search / New note / Today's note / Graph rows and vault switcher at the bottom, under the tree; Esc/scrim close it and focus returns to ☰; tabs and split hidden; the title shows at the top; 44px touch targets → UI-3
- [x] `shell.page-container` One page container for every content page (note, tag view, missing note): pane header with breadcrumb, then the note column; title, captions and lists left-aligned, never centred; the board uses the same container and left edge without a max width (brief § Page containers) → UI-3
- [x] `shell.missing-note` Missing note: empty state "This note does not exist" with "Create it", inside the page container → UI-3
- [x] `shell.root-route` `/` opens the vault's last note, or its index → UI-3

### Command palette, quick switcher, tag view

- [x] `palette.open` `⌘K` palette: empty = Recent notes + commands; typing = Notes (title, path and content snippet), Tags (with counts), Commands → UI-4
- [x] `palette.commands-prefix` `>` prefix = commands only → UI-4
- [x] `palette.commands` Commands: New note, Today's daily note, Toggle Markdown / Rendered (`⌘⇧M`), Open graph, Switch vault…, Toggle theme, Toggle linked notes panel, Open a note to the right…, Snapshot now, Open settings, Add vault…, Lock now (when a lock is set), Invite people… (team) → UI-4 (two tests: a solo part and a team part, owner decision 2026-12-08; "Lock now" with a lock set: a third part, `pin`, since UI-8)
- [x] `palette.quick-switcher` `⌘O` quick switcher: notes only, "Create note "…"" when no title matches → UI-4
- [x] `palette.modes` Vault mode ("Switch vault…") and link mode (picker for "Link to note" / `[[`) → UI-5 (both modes ship in UI-4; the test's link part needs UI-5's editor: "Add a block", the English slash menu, block test ids; orchestrator decision 2026-12-08)
- [x] `palette.keyboard` Keyboard: ↑ ↓ ↵, `⌘↵` opens to the right, Esc closes and returns focus, Tab stays inside; footer hints → UI-4
- [x] `palette.tag-view` Tag view (`/v/<vault>/tag/<tag>`): breadcrumb `vault / Tags / #tag`, `#tag` title, chip + note count line, one row per note with path and tags, all in the shared page container and left-aligned like a note → UI-4
- [x] `palette.mobile` Mobile: the palette and the quick switcher open as a full-width bottom sheet, the input at the bottom under the results (no footer hints) → UI-4

### Note page

- [x] `note.icon` Page icon from the `icon:` frontmatter key, above the title → UI-5
- [x] `note.title` Editable title (`h1`); Enter moves to the first block; renaming the title updates the `# ` heading → UI-5
- [x] `note.properties` Properties toggle; rows for each frontmatter key, `tags` as coloured chips linking to the tag view, list values as badges, `path` row; "Add property" → UI-5
- [x] `note.blocks` Blocks: paragraph, heading 1–3, bulleted, numbered (auto-numbered), to-do with checkbox (done = struck through), quote, divider → UI-5
- [x] `note.inline` Inline: wikilinks (resolved = link colour; unresolved = dashed, click creates the note), `#tags` as chips, `code`, **bold**, *italic* → UI-5
- [x] `note.live-preview` Live preview: the focused block shows its whole Markdown line; the prefix sets the block type (PRD-044 decision 3: adopted) → UI-5
- [x] `note.slash` Slash menu on `/`: Text, Heading 1–3, Bulleted list, Numbered list, To-do, Quote, Divider, Link to note, Today's date; filter as you type; ↑ ↓ ↵ Esc; Tab closes it → UI-5
- [x] `note.block-handle` Block handle (hover/focus) and `⌘/`: "Turn into" menu + Delete block → UI-5
- [x] `note.editing-keys` Enter splits (lists continue, empty list item turns into text), Backspace on an empty block removes it, ↑/↓ at the edges move between blocks, paste as plain text → UI-5
- [x] `note.placeholder` Placeholder "Type '/' for commands" on the focused empty block; "Add a block" button → UI-5
- [x] `note.markdown-mode` Markdown mode: the whole file (frontmatter included) in a monospace editor, with the file path under it → UI-5
- [x] `note.view-toggle` Rendered / Markdown segmented control in the top bar, remembered; visible on mobile, in the bottom bar → UI-5
- [x] `note.save-state` Save state: "Saving…" / "Saved" with a dot → UI-5
- [x] `note.read-only` Read-only vault: no editing, no New note, badge → UI-5
- [x] `note.rail-tabs` Right rail tabs with counts: Backlinks (title + line of context), Outgoing (unresolved ones offer "click to create"), Outline (indented headings, click jumps to the block) → UI-5
- [x] `note.rail-toggle` Right rail toggle; below 1280px the rail renders under the note → UI-5
- [x] `note.daily` Today's note creates the daily note from the vault's Foam template (`.foam/templates/daily-note.md`) when present, else `journal/YYYY-MM-DD.md` with the journal tag (PRD-044 decision 7) → UI-5
- [x] `note.width` Note width setting (Readable 720px / Full width) honoured by the note column → UI-5

### Graph

- [x] `graph.global` Global graph: node size by link count, label under each node, current note in primary, colours by tag / folder / none → UI-6
- [x] `graph.filters` Filters panel: Filter notes (dims non-matches), Tag, Colour by, Show orphans, help line → UI-6
- [x] `graph.zoom` Zoom out / in / fit; hover highlights the node's links; click opens the note → UI-6
- [x] `graph.list` "Linked notes (keyboard alternative)" list with link counts under the graph → UI-6
- [x] `graph.local` Local graph in the right rail (current note in the middle, neighbours around, click opens) + "Open graph" link → UI-6
- [x] `graph.mobile` Mobile: filters panel stacks below the graph (owner, 2026-12-07: mobile controls at the bottom) → UI-6

### Boards

- [x] `board.view` Board view: title, caption explaining it is a Markdown file, columns with card counts, cards with inline tags, done cards struck through, "Add card" → UI-7
- [x] `board.toggle` Top-bar control reads "Board | Markdown" (in the bottom bar on mobile); Markdown shows the file → UI-7

### Lock, sign-in, onboarding

- [x] `lock.pin` Lock card: logo, "Unlock FluffMind", location line, PIN as 6 one-digit fields (auto-advance, Backspace goes back, paste fills, auto-submit) → UI-8
- [x] `lock.password` Password lock: field + Show/Hide button (`aria-pressed`) → UI-8
- [x] `lock.lockout` Wrong attempts: "Wrong PIN. N attempts left."; after 5, "Too many attempts. Try again in N s." live countdown with fields disabled, delay doubling each lockout (the binary's limits: 30 s, then each further failure doubles it; the prototype follows them since UI-8) → UI-8
- [x] `lock.team-signin` Team sign-in: email + password, "No account? Ask an admin for an invitation link." → UI-8
- [x] `lock.onboarding` Onboarding: welcome, step 1 cards (Existing folder / New empty folder / Git remote), Name (error "Give the vault a name."), Folder path with solo/server help, step 2 snapshot radios + "no git" note, Back / Open vault; opens the new vault with a first note → UI-8

### Settings

- [x] `settings.layout` Settings layout: section list (Appearance, Vault, Agents, Security, Team in team mode) + pane filling the rest of the main area; mobile: horizontal section strip at the bottom, above the bottom bar → UI-9 (two tests: a team part and a solo part, owner decision 2026-12-08)
- [x] `settings.container` One settings content container: every section and every Team tab left-aligned with the same max width (`settings-content-width`); fields, tables and tabs take the container's full width; no per-section widths → UI-9
- [x] `settings.appearance` Appearance: Theme, Language (English / Français; not in the prototype yet), Open notes in (Rendered/Markdown), Note width → UI-9
- [x] `settings.vault` Vault: Name, Folder (read-only, help), Content roots, Git snapshots radios + status + "Snapshot now", owner-only notice, Danger zone "Remove vault…" with a confirm dialog that keeps the folder → UI-9
- [x] `settings.agents` Agents: MCP endpoint with copy, tokens table (name, scope chip, created, last used, Revoke with confirm), "Create token" dialog (name, scope) showing the secret once with copy → UI-9. App-wide since [[agents-4-settings-page]] (PRD-052 § 5, owner D4): one "Allow agents on <vault>" switch per vault (off by default), the endpoint and tokens under each vault that is on; the prototype was changed with it and the `settings-agents` baselines re-rendered
- [x] `settings.security-solo` Security (solo): lock mode No lock / PIN / Master password with the loopback note, Change… dialog (new + repeat), Lock now → UI-9 (two tests: `none`, and `pin` for Lock now on a PIN-locked instance)
- [x] `settings.security-team` Security (team): own sessions table, Sign out per session, Sign out everywhere, Change password… → UI-9
- [x] `settings.team-members` Team → Members: filter, Invite people, table (disabled badge, teams chips, role select, `⋯` menu: reset-password link, sign out everywhere, disable user) → UI-9
- [x] `settings.team-teams` Team → Teams: table with members and vaults, New team → UI-9
- [x] `settings.team-access` Team → Vault access: vault select, grants table (team chip or person, access select, Remove), Add team or person, role legend → UI-9
- [x] `settings.team-invites` Team → Invitations: pending links (grants, expiry, uses, Copy link, Revoke) → UI-9 (app: no Copy link on a pending row, § Deferred work)
- [x] `settings.invite-dialog` Invite dialog: team, vault + access, expiry, single use, "Create link" shows the link with copy and "no email is sent" → UI-9
- [x] `settings.mobile` Mobile: the Team tabs sit at the bottom of the section (sticky above the section strip); "Invite people", "New team" and "Create token" sit under their table, full width → UI-9

## Acceptance

- [ ] Every slice card above is `done`.
- [ ] Every item of § Definition of done = prototype parity is ticked, the whole parity suite is green on the `app` target (no `fixme`, every screen required), and the owner signed off on parity (UI-10).
- [ ] Owner checkpoints 1 and 2 recorded in § Owner checkpoints.
- [ ] PRD-044 success metrics checked and written in the PRD; PRD-044 → shipped.
- [ ] `prototypes/ui-redesign/` deleted, only in UI-10.
