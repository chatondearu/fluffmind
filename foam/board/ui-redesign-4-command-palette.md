---
title: "feat(web): command palette, quick switcher and [[ link picker"
status: backlog
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r4a-spa-front-door, ui-redesign-3-app-shell]
---

Slice UI-4 of [[../../prd/PRD-044-ui-redesign|PRD-044]] (size **M**). Epic: [[epic-ui-redesign]].

## Goal

`⌘K` searches notes (title and content, via the Rust search API), tags and commands; `⌘O` jumps to a note; the same component picks `[[` link targets in the editor.

## Acceptance

- [ ] Modes: all (`⌘K`; empty = recent notes + common commands; `>` = commands only), notes (`⌘O`, "Create note …" when nothing matches), link (inserts `[[id]]`), vaults.
- [ ] Commands: new note, today's note, toggle Markdown, open graph, switch vault, split right, toggle right rail, toggle theme, snapshot now, lock (when a lock is set), invite (team admins), settings.
- [ ] `⌘↵` opens the result to the right; results show path or a content snippet.
- [ ] Typing `[[` in the editor opens the link picker; the prompt-dialog link flow and the `<datalist>` in `NoteLinkBlock` are removed.
- [ ] A11y: `combobox` + `listbox` + `aria-activedescendant`; focus trapped while open and restored on close; works with a screen reader (results count announced).
- [ ] Search latency: results under 100 ms on a 5 000-note vault (measured, written here).
- [ ] `cda-design-loop` at 375/768/1440 with the palette open (empty, query, commands): PASS or PASS_WITH_NITS.
