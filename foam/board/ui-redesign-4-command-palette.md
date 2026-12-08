---
title: "feat(web): command palette, quick switcher and [[ link picker"
status: backlog
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r4a-spa-front-door, ui-redesign-0-parity-suite, ui-redesign-3-app-shell]
---

Slice UI-4 of [[../../prd/PRD-044-ui-redesign|PRD-044]] (size **M**). Epic: [[epic-ui-redesign]].

## Goal

`⌘K` searches notes (title and content, via the Rust search API), tags and commands; `⌘O` jumps to a note; the same component picks `[[` link targets in the editor.

## Prototype reference

Match the prototype palette (`⌘K` empty, with a query such as "onbo", with `>`), quick switcher (`⌘O` with an unknown title), "Switch vault…", the link picker (slash menu → Link to note) and the tag view `#/v/handbook/tag/process`, and the palette at 375px (bottom sheet). Parity items: [[epic-ui-redesign]] § Command palette, quick switcher, tag view. The `cda-design-loop` pass compares each of these states with the app at 375/768/1440.

## Acceptance

- [ ] Modes: all (`⌘K`; empty = recent notes + common commands; `>` = commands only), notes (`⌘O`, "Create note …" when nothing matches), link (inserts `[[id]]`), vaults.
- [ ] Commands: new note, today's note, toggle Markdown, open graph, switch vault, split right, toggle right rail, toggle theme, snapshot now, lock (when a lock is set), invite (team admins), settings.
- [ ] `⌘↵` opens the result to the right; results show path or a content snippet.
- [ ] Mobile (< 768px), owner 2026-12-07 "mobile tout en bas": the palette and the quick switcher open as a full-width **bottom sheet**, the input at the bottom under the results, no keyboard-hint footer. Parity: `palette.mobile`. **Keyboard rule** (UI-3): with the on-screen keyboard open, the sheet and its input stay above the keyboard (`interactive-widget=resizes-content` on Android; on iOS the sheet is lifted by `innerHeight − visualViewport.height − visualViewport.offsetTop`, as the prototype's `fitPalette` does) and the sheet pads by `env(safe-area-inset-bottom)`. Checked on an iPhone (Safari) and an Android phone (Chrome).
- [ ] Tag view `/v/<vault>/tag/<tag>` (opened from tag chips, the sidebar Tags section and palette tag results): breadcrumb, `#tag` title, chip + note count, rows with path and tags, in UI-3's shared page container, left-aligned like a note (not centred).
- [ ] Typing `[[` in the editor opens the link picker; the prompt-dialog link flow and the `<datalist>` in `NoteLinkBlock` are removed.
- [ ] A11y: `combobox` + `listbox` + `aria-activedescendant`; focus trapped while open and restored on close; works with a screen reader (results count announced).
- [ ] Search latency: results under 100 ms on a 5 000-note vault (measured, written here).
- [ ] `cda-design-loop` at 375/768/1440 with the palette open (empty, query, commands): PASS or PASS_WITH_NITS.
- [ ] Starts only after owner checkpoint 1 ([[epic-ui-redesign]] § Owner checkpoints).
- [ ] **Parity tests**: this card's items and the `tag` and `palette` screens in `e2e/parity/status.json` set `done: true` and pass on the `app` target (`pnpm run test:parity --grep @ui-redesign-4-command-palette`); each ticked epic checklist line names its passing test id. `palette.commands` opens a solo (PIN) page and a team page in one test, which no single app instance runs (`e2e/parity/README.md` § Targets): split it into a solo part and a team part under the same item id, each running on its own instance (owner decision 2026-12-08, as `shell.vault-menu` / `settings.vault` were split admin/member in #186). The meta check "every status.json item has exactly one test" then allows one test per shape. No change to the prototype.
- [ ] **No silent deferral**: anything in this card's prototype reference that is not shipped has a new card linked from [[epic-ui-redesign]] § Deferred work; review blocks otherwise.
