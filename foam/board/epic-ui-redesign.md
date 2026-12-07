---
title: "epic: UI/UX redesign — Notion look, Obsidian navigation, for Markdown vaults"
status: backlog
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r4a-spa-front-door]
---

PRD: [[../../prd/PRD-044-ui-redesign|PRD-044]] (§ Decisions, 2026-12-07) · Design system: root `DESIGN.md` · Prototype: `prototypes/ui-redesign/` (temporary) · Sibling epic: [[epic-rust-core]]

## Goal

One calm, accessible UI for opening, editing and browsing Markdown vaults (Foam project vaults, agent memory): Notion's visual language and editor, Obsidian's navigation (file explorer, tabs, quick switcher, graph, backlinks), the same shell for a solo laptop and a VPS team.

## Timing

Starts after Rust-core **R4a** (the UI becomes an SPA served by the binary), so the auth middleware, session composable, WebSocket and server-rendered note HTML are not redone twice. Slices with auth screens also wait for their Rust slice (R4b lock, R5a team, R6 tokens). The prototype is reviewed by the owner before UI-1 starts: **validated by the owner on 2026-12-07**, after the layout fixes of #171.

## Slices, in order

Sizes: S ≤ 1 day, M 2–5 days, L 1–2 weeks.

| # | Card | Size | Blocked by |
| - | ---- | ---- | ---------- |
| UI-1 | [[ui-redesign-1-tokens]] | M | R4a |
| UI-2 | [[ui-redesign-2-components]] | M | UI-1 |
| UI-3 | [[ui-redesign-3-app-shell]] | L | UI-2, R5c ([[rust-core-user-prefs]]) |
| UI-4 | [[ui-redesign-4-command-palette]] | M | UI-3 |
| UI-5 | [[ui-redesign-5-note-page]] | L | UI-3 |
| UI-6 | [[ui-redesign-6-graph]] | M | UI-3 |
| UI-7 | [[ui-redesign-7-boards]] | S | UI-3 |
| UI-8 | [[ui-redesign-8-lock-onboarding]] | M | UI-3, R4b |
| UI-9 | [[ui-redesign-9-settings-team]] | L | UI-3, R5a, R6 |
| UI-10 | [[ui-redesign-10-cleanup]] | S | UI-1…UI-9 |

UI-4…UI-7 can run in parallel once UI-3 is done. Rule from PLAN-043: UI work runs alongside Rust slices and targets the API contract shared by both stacks.

## Definition of done for every slice

- [ ] Its routes match the **prototype screens named in its card** (`prototypes/ui-redesign/`, opened locally): same layout, content, states and interactions, with the real data.
- [ ] Its routes pass `cda-design-loop` at **375 / 768 / 1440** against the root `DESIGN.md` (the loop's default path) **and side by side with the same prototype screen at the same widths**: PASS or PASS_WITH_NITS, both sets of screenshots in the PR, every difference listed (fixed, or accepted by the owner). SKIP_VISUAL does not count as done.
- [ ] The parity items it owns (below) are ticked in this file in the same PR.
- [ ] A11y: keyboard-only walk-through of the slice's flows, visible focus everywhere, no axe-core serious/critical issue on its routes, both themes.
- [ ] No new hex colour or arbitrary `bg-[…]`/`text-[…]` in `apps/web` or `packages/editor-blocks` (tokens only); the token lint rule from UI-1 passes.
- [ ] i18n: every string the slice adds or touches is in the EN and FR message files, none hard-coded; its routes checked in both locales.
- [ ] `pnpm lint`, `pnpm typecheck`, the SPA build and the existing tests green.

## Definition of done = prototype parity

Owner, 2026-12-07: if we go with the prototype, the shipped UI goes **all the way** to it. Every screen, menu, interaction and state of `prototypes/ui-redesign/` is listed here with the card that ships it. Nothing in the prototype is without an owning card; a slice ticks its items when it merges. The prototype folder stays until UI-10, and UI-10 deletes it only when every box is ticked and the owner signs off. Content-position issues the owner reports on the prototype are fixed in the prototype first, then carried by the owning card.

Not in scope of parity: the dashed "Prototype controls" panel (review tool only) and the fake data in `data.js`.

### Foundations

- [ ] Light and dark tokens (`tokens.css` values), no flash of the wrong theme on load → UI-1
- [ ] System / Light / Dark follows the OS when "System" → UI-1
- [ ] Lucide line icons (UnoCSS `preset-icons`, PRD-044 decision 6) everywhere instead of Unicode glyphs (search, plus, settings, chevrons, file, folder, graph, panels, split, lock, sun/moon, tag, ×, ⋯, menu, calendar, board, grip, code, users, key, star, check, link, copy, git, trash) → UI-1
- [ ] Inter (prototype falls back to the system font) and the type scale of the brief → UI-1
- [ ] Every UI string from the EN / FR message files (English default; the prototype is English only, French is added on top) → UI-1 (setup), each slice for its screens
- [ ] Buttons primary / secondary / ghost / danger / danger-fill, icon buttons with labels → UI-2
- [ ] Text fields, selects, radio groups, checkboxes with label, help and error text → UI-2
- [ ] Segmented control (`aria-pressed`) and underline tabs (ARIA tabs) → UI-2
- [ ] Menus: keyboard arrows, Esc returns focus to the trigger, outside click closes, opens above when no room below → UI-2
- [ ] Modal dialog (native-dialog behaviour: focus inside, Esc, backdrop, focus back to the trigger), Enter submits the primary action → UI-2
- [ ] Toasts at the bottom centre, `role="status"`, auto-dismiss; "Copied: …" after every copy button → UI-2
- [ ] Secret/endpoint box with a copy button → UI-2

### App shell

- [ ] Skip link, landmarks (`nav` sidebar, `main`, `aside` rail), route changes announced → UI-3
- [ ] Sidebar head: vault button (letter avatar in a tag tint, name, chevron) → UI-3
- [ ] Vault menu: "Vaults" heading, one row per vault with ✓ on the current one, read-only / role / "agents" hints, "Add vault…" (solo owner, admins), "Vault settings"; switching keeps the last note per vault → UI-3
- [ ] Sidebar rows: Search (`⌘K` hint), New note (hidden on read-only vaults), Today's note, Graph (current state when on the graph) → UI-3
- [ ] Pinned section, pins stored per user (PRD-044 decision 4) → UI-3
- [ ] Notes section: "+" button, file tree with folder rows (chevron + folder icon, `aria-expanded`), note rows (file or board icon, `aria-current`), indentation per level, expanded state remembered, the path to the current note auto-expanded → UI-3
- [ ] Row `⋯` menu visible on hover **and** keyboard focus: Open in new tab, Open to the right, Copy link, Show Markdown, Rename… (dialog, refuses an existing path), Delete… (confirm dialog, danger) → UI-3
- [ ] Tags section: coloured dot, name, count; current tag highlighted → UI-3
- [ ] Sidebar footer: Settings, Light/Dark theme toggle, Lock (only when a lock is set), Git snapshot status with dot → UI-3
- [ ] Top bar: sidebar toggle (`⌘\`, hides the sidebar), tab strip, note `⋯` menu (same items as the row menu) → UI-3
- [ ] Tabs: one per open note, current highlighted, close button per tab, `⌘`/`Ctrl`-click opens a new tab, kept per vault in localStorage (PRD-044 decision 5) → UI-3
- [ ] Split: button, `Alt`-click and "Open to the right"; the right pane has its own header and a close button; links clicked in the right pane open there; one note is never open in both panes → UI-3
- [ ] Pane header: breadcrumb `vault / folders / note`, Read-only badge → UI-3
- [ ] Mobile (< 768px): ☰ opens the sidebar as a drawer with a scrim, Esc/scrim close it and focus returns to ☰; tabs and split hidden; the title shows in the top bar; 44px touch targets → UI-3
- [ ] One page container for every content page (note, tag view, missing note): pane header with breadcrumb, then the note column; title, captions and lists left-aligned, never centred; the board uses the same container and left edge without a max width (brief § Page containers) → UI-3
- [ ] Missing note: empty state "This note does not exist" with "Create it", inside the page container → UI-3
- [ ] `/` opens the vault's last note, or its index → UI-3

### Command palette, quick switcher, tag view

- [ ] `⌘K` palette: empty = Recent notes + commands; typing = Notes (title, path and content snippet), Tags (with counts), Commands → UI-4
- [ ] `>` prefix = commands only → UI-4
- [ ] Commands: New note, Today's daily note, Toggle Markdown / Rendered (`⌘⇧M`), Open graph, Switch vault…, Toggle theme, Toggle linked notes panel, Open a note to the right…, Snapshot now, Open settings, Add vault…, Lock now (when a lock is set), Invite people… (team) → UI-4
- [ ] `⌘O` quick switcher: notes only, "Create note "…"" when no title matches → UI-4
- [ ] Vault mode ("Switch vault…") and link mode (picker for "Link to note" / `[[`) → UI-4
- [ ] Keyboard: ↑ ↓ ↵, `⌘↵` opens to the right, Esc closes and returns focus, Tab stays inside; footer hints → UI-4
- [ ] Tag view (`/v/<vault>/tag/<tag>`): breadcrumb `vault / Tags / #tag`, `#tag` title, chip + note count line, one row per note with path and tags, all in the shared page container and left-aligned like a note → UI-4

### Note page

- [ ] Page icon from the `icon:` frontmatter key, above the title → UI-5
- [ ] Editable title (`h1`); Enter moves to the first block; renaming the title updates the `# ` heading → UI-5
- [ ] Properties toggle; rows for each frontmatter key, `tags` as coloured chips linking to the tag view, list values as badges, `path` row; "Add property" → UI-5
- [ ] Blocks: paragraph, heading 1–3, bulleted, numbered (auto-numbered), to-do with checkbox (done = struck through), quote, divider → UI-5
- [ ] Inline: wikilinks (resolved = link colour; unresolved = dashed, click creates the note), `#tags` as chips, `code`, **bold**, *italic* → UI-5
- [ ] Live preview: the focused block shows its whole Markdown line; the prefix sets the block type (PRD-044 decision 3: adopted) → UI-5
- [ ] Slash menu on `/`: Text, Heading 1–3, Bulleted list, Numbered list, To-do, Quote, Divider, Link to note, Today's date; filter as you type; ↑ ↓ ↵ Esc; Tab closes it → UI-5
- [ ] Block handle (hover/focus) and `⌘/`: "Turn into" menu + Delete block → UI-5
- [ ] Enter splits (lists continue, empty list item turns into text), Backspace on an empty block removes it, ↑/↓ at the edges move between blocks, paste as plain text → UI-5
- [ ] Placeholder "Type '/' for commands" on the focused empty block; "Add a block" button → UI-5
- [ ] Markdown mode: the whole file (frontmatter included) in a monospace editor, with the file path under it → UI-5
- [ ] Rendered / Markdown segmented control in the top bar, remembered → UI-5
- [ ] Save state: "Saving…" / "Saved" with a dot → UI-5
- [ ] Read-only vault: no editing, no New note, badge → UI-5
- [ ] Right rail tabs with counts: Backlinks (title + line of context), Outgoing (unresolved ones offer "click to create"), Outline (indented headings, click jumps to the block) → UI-5
- [ ] Right rail toggle; below 1280px the rail renders under the note → UI-5
- [ ] Today's note creates the daily note from the vault's Foam template (`.foam/templates/daily-note.md`) when present, else `journal/YYYY-MM-DD.md` with the journal tag (PRD-044 decision 7) → UI-5
- [ ] Note width setting (Readable 720px / Full width) honoured by the note column → UI-5

### Graph

- [ ] Global graph: node size by link count, label under each node, current note in primary, colours by tag / folder / none → UI-6
- [ ] Filters panel: Filter notes (dims non-matches), Tag, Colour by, Show orphans, help line → UI-6
- [ ] Zoom out / in / fit; hover highlights the node's links; click opens the note → UI-6
- [ ] "Linked notes (keyboard alternative)" list with link counts under the graph → UI-6
- [ ] Local graph in the right rail (current note in the middle, neighbours around, click opens) + "Open graph" link → UI-6
- [ ] Mobile: filters panel stacks above the graph → UI-6

### Boards

- [ ] Board view: title, caption explaining it is a Markdown file, columns with card counts, cards with inline tags, done cards struck through, "Add card" → UI-7
- [ ] Top-bar control reads "Board | Markdown"; Markdown shows the file → UI-7

### Lock, sign-in, onboarding

- [ ] Lock card: logo, "Unlock FluffMind", location line, PIN as 6 one-digit fields (auto-advance, Backspace goes back, paste fills, auto-submit) → UI-8
- [ ] Password lock: field + Show/Hide button (`aria-pressed`) → UI-8
- [ ] Wrong attempts: "Wrong PIN. N attempts left."; after 5, "Too many attempts. Try again in N s." live countdown with fields disabled, delay doubling each lockout → UI-8
- [ ] Team sign-in: email + password, "No account? Ask an admin for an invitation link." → UI-8
- [ ] Onboarding: welcome, step 1 cards (Existing folder / New empty folder / Git remote), Name (error "Give the vault a name."), Folder path with solo/server help, step 2 snapshot radios + "no git" note, Back / Open vault; opens the new vault with a first note → UI-8

### Settings

- [ ] Settings layout: section list (Appearance, Vault, Agents, Security, Team in team mode) + pane filling the rest of the main area; mobile: horizontal section list → UI-9
- [ ] One settings content container: every section and every Team tab left-aligned with the same max width (`settings-content-width`); fields, tables and tabs take the container's full width; no per-section widths → UI-9
- [ ] Appearance: Theme, Language (English / Français), Open notes in (Rendered/Markdown), Note width → UI-9
- [ ] Vault: Name, Folder (read-only, help), Content roots, Git snapshots radios + status + "Snapshot now", owner-only notice, Danger zone "Remove vault…" with a confirm dialog that keeps the folder → UI-9
- [ ] Agents: MCP endpoint with copy, tokens table (name, scope chip, created, last used, Revoke with confirm), "Create token" dialog (name, scope) showing the secret once with copy → UI-9
- [ ] Security (solo): lock mode No lock / PIN / Master password with the loopback note, Change… dialog (new + repeat), Lock now → UI-9
- [ ] Security (team): own sessions table, Sign out per session, Sign out everywhere, Change password… → UI-9
- [ ] Team → Members: filter, Invite people, table (disabled badge, teams chips, role select, `⋯` menu: reset-password link, sign out everywhere, disable user) → UI-9
- [ ] Team → Teams: table with members and vaults, New team → UI-9
- [ ] Team → Vault access: vault select, grants table (team chip or person, access select, Remove), Add team or person, role legend → UI-9
- [ ] Team → Invitations: pending links (grants, expiry, uses, Copy link, Revoke) → UI-9
- [ ] Invite dialog: team, vault + access, expiry, single use, "Create link" shows the link with copy and "no email is sent" → UI-9

## Acceptance

- [ ] Every slice card above is `done`.
- [ ] Every item of § Definition of done = prototype parity is ticked, and the owner signed off on parity (UI-10).
- [ ] PRD-044 success metrics checked and written in the PRD; PRD-044 → shipped.
- [ ] `prototypes/ui-redesign/` deleted, only in UI-10.
