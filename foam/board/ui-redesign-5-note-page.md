---
title: "feat(web): note page with properties, Rendered/Markdown toggle and right rail"
status: in-review
priority: P1
updated: 2026-12-08
blocked_by: [rust-core-r4a-spa-front-door, ui-redesign-0-parity-suite, ui-redesign-3-app-shell]
---

Slice UI-5 of [[../../prd/PRD-044-ui-redesign|PRD-044]] (size **L**). Epic: [[epic-ui-redesign]].

PR: https://github.com/chatondearu/fluffmind/pull/190

## Goal

The note page from wireframes 1–2: optional icon, title as `h1`, properties under the title, the ADR-008 block editor restyled, a Rendered ⇄ Markdown toggle, and a right rail with Backlinks / Outgoing / Outline and the local graph.

## Prototype reference

Match the prototype note page: `#/v/handbook/n/guides/onboarding` (icon, title, properties, tasks, wikilinks, unresolved link, tags, quote), editing a line, the slash menu, the `⌘/` "Turn into" menu, Markdown mode, the right rail tabs and local graph, `#/v/archive/n/index` in team mode (read-only), and "Today's note". Parity items: [[epic-ui-redesign]] § Note page. The `cda-design-loop` pass compares these states with the app at 375/768/1440.

## Live preview spike (findings, 2026-12-08)

On the ADR-008 engine (contenteditable + markdown-as-you-type, remark round trip), no new
editor engine:

- **Fits as one block component.** Text, headings, list items, to-dos and quotes share one
  `LineBlock` (`packages/editor-blocks`): a type change while typing (`## ` removed) keeps the
  same element and the caret. Not focused, the line renders its inlines (DOM built from text
  nodes, never HTML from the note); focused, it is its whole Markdown line as plain text
  (`line-block.ts`: `blockToLine` / `lineToBlock`, offsets in the raw line). Every keystroke
  re-parses the line into the block model, so autosave and Markdown mode always see the
  current note. Lines that become other blocks (`---`, a fence, pasted lines) are promoted on
  blur by the existing `promoteBlockFromMarkdown`.
- **Caret on click goes to the end** of the raw line (as the prototype does): the raw line has
  other offsets than the rendered text, and mapping them is not worth its code for now.
- **Kept on the old surfaces:** callout, code, Mermaid, table and image blocks are not lines;
  they keep their editors. The selection toolbar (bold / italic / link buttons) and "Copy
  block" are gone with the line blocks (the prototype has neither): `⌘B` / `⌘I` / `⌘E` wrap the
  selection in Markdown, links are typed (`[text](url)`, `[[` opens the picker).
- **Found on the way:** the model returned by `defineModel` shows a write only after the parent
  re-renders, so the block to focus after Enter was read from the old list; the editor now keeps
  a local copy that is current at once.

## Acceptance

- [x] Properties: frontmatter rows (tags as coloured chips, path shown), add/edit/remove writes YAML; the Properties modal is removed.
- [x] Rendered ⇄ Markdown toggle in the top bar (`⌘⇧M`), remembered per vault; both modes share the save state. On mobile (< 768px, owner 2026-12-07 "mobile tout en bas") the toggle stays visible, in UI-3's bottom bar (parity: `note.view-toggle`).
- [x] Live preview (owner, 2026-12-07, PRD-044 decision 3: **yes**): the focused block shows its raw Markdown line, the others stay rendered, the line prefix sets the block type. A spike on the ADR-008 editor comes first (findings written here); no new editor engine.
- [x] Wikilinks: resolved = link colour; unresolved = dashed, click creates the note. Tag chips link to the tag view.
- [x] Right rail tabs with context snippets; local graph (depth 1); below 1280px the rail renders under the note.
- [x] "Today's note" command and sidebar row follow the Foam daily-note convention (PRD-044 decision 7): when the vault has `.foam/templates/daily-note.md`, the note is created from it (Foam template variables such as `$FOAM_DATE_YEAR`, location from its `foam_template.filepath`); otherwise `journal/YYYY-MM-DD.md` from a built-in template. Opens the existing note when it already exists. Test with a Foam vault fixture.
- [x] Note width setting (Readable 720px / Full width, set in UI-9's Appearance) applied to the note column.
- [x] Save state shows Saved / Saving… / error with text (not colour only); errors announced (`role="alert"`).
- [x] A11y: slash menu is a `listbox` with `aria-activedescendant`; block handle and block menu reachable from the keyboard (`⌘/`); task checkboxes labelled; image blocks require alt text or mark decorative.
- [x] `cda-design-loop` at 375/768/1440 on a long note, a note with frontmatter, Markdown mode and a read-only vault: PASS or PASS_WITH_NITS.
- [x] Starts only after owner checkpoint 1 ([[epic-ui-redesign]] § Owner checkpoints).
- [x] **Parity tests**: this card's items and the `note` and `palette` screens (`palette` moved here from UI-4: it is the palette over this card's note page) in `e2e/parity/status.json` set `done: true` and pass on the `app` target (`pnpm run test:parity --grep @ui-redesign-5-note-page`); each ticked epic checklist line names its passing test id. Includes `found.segmented-tabs`, moved here from UI-2 (its test uses the top-bar "Editor mode" switch and the rail "Linked notes" tabs): build them from the UI-2 `SegmentedControl` and `Tabs`. The `note.block-handle` "Turn into" menu replaces the `BlockToolbar` type popup (UI-2 moved its buttons to `FluffmindButton` but kept the popup, which keeps the editor's focus) with `FluffmindMenu`. Includes `palette.modes`, moved here from UI-4 (orchestrator, 2026-12-08): UI-4 ships the vault mode and the `[[` link picker, but the test's link part opens "Link to note" from this card's slash menu ("Add a block", `/link`) and reads the `block-p` / `wikilink` test ids; the slash item opens the palette's link mode (`usePalette().open('link', …)`, or the editor's `requestInlinePrompt('wikilink')`, which `ShellInlinePrompt` routes there).
- [x] **Foam daily-note template check** (the prototype has no template, so the parity suite cannot cover it): an app test with a Foam vault fixture that has `.foam/templates/daily-note.md` (with `foam_template.filepath` and `$FOAM_DATE_*` variables) proves "Today's note" creates the note from it at the templated path, opens the existing one on a second click, and falls back to `journal/YYYY-MM-DD.md` without the template.
- [x] **No silent deferral**: anything in this card's prototype reference that is not shipped has a new card linked from [[epic-ui-redesign]] § Deferred work; review blocks otherwise.

Notes on the ticks (PR #190): the "Turn into" menu is the slash menu's listbox (`role="listbox"`,
`aria-activedescendant`, the caret stays in the block), not `FluffmindMenu` (a `menu` of
`menuitem`s): `note.block-handle` reads a listbox of options, as the prototype does. The Foam
template check is `apps/web/app/utils/daily-note.core.test.ts` against the binary (CI job
`parity`). The design loop: app vs prototype at 375/768/1440, dark theme, French, Markdown mode,
read-only Archive, slash and Turn into menus — PASS_WITH_NITS (nit: the rail lists backlinks by
title, the prototype in its data order); the `note` and `palette` screens pass `parity-ui`.
