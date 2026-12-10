---
title: "feat(web): new note from template — Obsidian and Foam variables, template picker, root \"+\" and folder menu items"
status: backlog
priority: P2
updated: 2026-12-11
blocked_by: [templates-1-folder-setting, tree-root-new-menu, media-2-tree-files]
---

Epic: [[epic-templates]] · PRD [[../../prd/PRD-049-templates|PRD-049]] § 6 (SPA) · Plan
[[../../plans/PLAN-049-templates|PLAN-049]] (T2).

## Goal

"From template…" in the root "+" menu and "New note from template…" in a folder row's menu create a
note from a picked template, variables filled, and open it.

## Scope

- `DESIGN.md` first: the palette's `template` mode (rows = template title + path in `caption`;
  empty state) and the two menu items.
- `utils/templates.ts` (pure, tests):
  - `templatesOf(notes, folder)`: notes under the folder, sorted by title;
  - `expandTemplate(text, { title, now, locale })`: Obsidian `{{title}}`, `{{date}}`, `{{time}}`,
    `{{date:FORMAT}}`, `{{time:FORMAT}}` (tokens `YYYY YY MMMM MMM MM M DD D Do dddd ddd HH H hh h
    mm ss A a WW W X`, `[literal]`; names in the app locale) and Foam `$NAME` / `${NAME}` through
    `utils/daily-note.ts` (`foamVariables` takes the title; `FOAM_SELECTED_TEXT` empty; `$1` /
    `${1:default}` → default or empty); unknown names unchanged;
  - `fromTemplate(text)`: drops `foam_template` and an empty frontmatter left behind (the
    `dailyNote` rule, shared rather than copied).
- Palette `template` mode (`utils/palette.ts`, `CommandPalette.vue`): templates of the vault,
  filtered by title as typed; empty state "No templates in <folder>/" + "Add notes to that folder to
  use them as templates".
- Menus: `utils/tree-menu.ts` `rowMenu` adds `newFromTemplate` after `newNote` for folders and as
  the third item of the root menu ([[tree-root-new-menu]]); `RowMenuItems.vue` runs it:
  `useShell().newNote(vault, folder, content)` (an optional content argument; name `untitled`, …),
  content = `fromTemplate(expandTemplate(template, { title: t('note.untitled'), … }))`. A `title`
  in the template's frontmatter stays in the new note, which has none of its own (owner,
  2026-12-11).
- Special folders: the predicate of [[media-2-tree-files]] includes `VaultInfo.templates`.
- i18n EN/FR; `apps/web/AGENTS.md` (templates); user guide `apps/docs/guide/templates.md` (folder,
  variables, both menus).

## Acceptance

- [ ] `templates/Meeting.md` (`---\ndate: {{date}}\ntags: [meeting]\nfoam_template:\n  name: M\n---\n# {{title}}\n`):
      `meetings` row → New note from template… → Meeting creates `meetings/untitled.md` with
      `date: 2026-12-10`, `tags: [meeting]`, no `foam_template`, `# Untitled`, and opens it.
- [ ] Root "+" → From template… creates it at the root (first content root).
- [ ] A template with `title: Weekly` gives a new note with `title: Weekly`.
- [ ] A vault without templates shows the empty state; a reader sees neither item.
- [ ] "Show special folders" off hides `templates/`.
- [ ] `cda-design-loop` 375 / 768 / 1440; `pnpm lint`, `typecheck`, `test` green.

## Guard tests

- Vitest: `expandTemplate` per token and syntax (EN and FR names), `fromTemplate`, `templatesOf`,
  `rowMenu` with `newFromTemplate`, palette `template` filtering.
- Playwright (app-only spec): From template… in a folder, file content read from disk.
