---
title: "feat(web): new note from template — Obsidian and Foam variables, template picker, root \"+\" and folder menu items"
status: in-progress
priority: P2
updated: 2026-12-12
blocked_by: [templates-1-folder-setting, tree-root-new-menu, media-2-tree-files]
---

Epic: [[epic-templates]] · PRD [[../../prd/PRD-049-templates|PRD-049]] § 6 (SPA) · Plan
[[../../plans/PLAN-049-templates|PLAN-049]] (T2). Size L. After [[media-2-tree-files]]: both edit
`utils/tree-menu.ts` and `RowMenuItems.vue` (one after the other).

## What main has (checked 2026-12-12)

- T1: `VaultInfo.templates` (`composables/useVaults.ts`): the resolved templates folder
  (vault-relative; absent from an older remote = `templates`).
- [[tree-root-new-menu]]: `rowMenu('root', rights)` gives `['newNote', 'newFolder']` (`[]` for a
  reader); `RowMenuItems.vue` labels them `tree.menu.rootNewNote` / `rootNewFolder` and runs
  `useShell().newNote(vault, path)` / `newFolder(vault, path)`, both resolving `''` to the first
  content root. `newNote(vault, dir)` writes `# Untitled` through `createNote(vault, id, content)`.
- `utils/daily-note.ts`: `foamVariables(now)` sets `FOAM_TITLE` / `FOAM_SLUG` to the date (no
  title argument); `expandFoamVariables` matches `[A-Z_]+` names only (no `$1` tabstops);
  `dailyNote` drops `foam_template` and an empty frontmatter inline.
- `utils/palette.ts` `PaletteMode`: `all | notes | link | vaults | folder`.
- [[media-2-tree-files]] (PR #268): `useSpecialFolders` already hides the templates folder with
  "Show special folders" off: nothing to add here, only the acceptance check below.

## Decision D12 (2026-12-12)

Templates may hold unquoted variables in frontmatter, which the index refuses, and the notes API
returns parsed frontmatter: two read routes give the raw files
(`GET /api/vaults/{vault}/templates/files[/{*path}]`, PRD-049 § 6 and § 9). The picker uses them
instead of the notes list and `GET /api/notes/{id}` named in § Scope below.

## Goal

"From template…" in the root "+" menu and "New note from template…" in a folder row's menu create a
note from a picked template, variables filled, and open it.

## Scope

- `DESIGN.md` first: the palette's `template` mode (rows = template file name without `.md`, path
  in `caption`; empty state) and the two menu items.
- `utils/templates.ts` (pure, tests):
  - `templatesOf(notes, folder)`: notes whose id is under the folder, labelled and sorted by file
    name (PRD-049 D8, owner 2026-12-12: a template's indexed title is often `{{title}}`, since
    unquoted `{{…}}` is not valid YAML and the heading wins);
  - `expandTemplate(text, { title, now, locale })`: Obsidian `{{title}}`, `{{date}}`
    (`YYYY-MM-DD`), `{{time}}` (`HH:mm`), `{{date:FORMAT}}`, `{{time:FORMAT}}` (tokens `YYYY YY
    MMMM MMM MM M DD D Do dddd ddd HH H hh h mm ss A a WW W X`, `[literal]`; month and day names in
    the app locale, EN/FR) and Foam `$NAME` / `${NAME}` through `utils/daily-note.ts`
    (`foamVariables` gains a title argument, "Today's note" passing the date as today;
    `FOAM_SELECTED_TEXT` empty; `$1` / `${1:default}` → default or empty); unknown names unchanged;
    variables inside the frontmatter expanded too (expand the text first, then parse);
  - `fromTemplate(text)`: drops `foam_template` and an empty frontmatter left behind: move the
    `dailyNote` rule into one shared helper, `dailyNote` calls it.
- Palette `template` mode (`utils/palette.ts`, `CommandPalette.vue`): templates of the vault
  (`VaultInfo.templates`), filtered as typed; empty state "No templates in <folder>/" + "Add notes
  to that folder to use them as templates".
- Menus: `utils/tree-menu.ts` `RowAction` gains `newFromTemplate`; `rowMenu` puts it after
  `newNote` for folders and third in the root menu (writers only); the root "+" keeps its name "Add
  a note to the root" / "Ajouter une note à la racine" (PRD-049 D9, owner 2026-12-12). `RowMenuItems.vue` runs it:
  palette `template` → `GET` the template note → `useShell().newNote(vault, folder, content)` (an
  optional content argument; name `untitled`, `untitled-2`, …), content =
  `fromTemplate(expandTemplate(template, { title: t('note.untitled'), … }))`. A `title` in the
  template's frontmatter stays in the new note, which has none of its own (PRD-049 D7,
  2026-12-11).
- i18n EN/FR (`tree.menu.newFromTemplate`, `tree.menu.rootFromTemplate`, palette strings);
  `apps/web/AGENTS.md` (templates); user guide `apps/docs/guide/templates.md` (folder, variables,
  both menus).

## Acceptance

- [ ] `templates/Meeting.md` (`---\ndate: {{date}}\ntags: [meeting]\nfoam_template:\n  name: M\n---\n# {{title}}\n`):
      `meetings` row → New note from template… → Meeting creates `meetings/untitled.md` with
      `date: <today>`, `tags: [meeting]`, no `foam_template`, `# Untitled`, and opens it.
- [ ] Root "+" → From template… creates it at the root (first content root).
- [ ] A template with `title: Weekly` gives a new note with `title: Weekly`.
- [ ] The picker lists `Meeting` (file name), not `{{title}}`.
- [ ] A vault without templates shows the empty state; a reader sees neither item.
- [ ] "Show special folders" off hides `templates/` (from [[media-2-tree-files]]).
- [ ] A remote vault with write: works (notes API relayed).
- [ ] `cda-design-loop` 375 / 768 / 1440 (see § Visual review); `pnpm lint`, `typecheck`, `test`
      green.

## Guard tests

- Vitest: `expandTemplate` per token and syntax (EN and FR names, `[literal]`, Foam braced / bare /
  tabstops, unknown names), `fromTemplate`, `templatesOf`, `rowMenu` with `newFromTemplate` (folder,
  root, reader), palette `template` filtering and empty state; `dailyNote` tests still green.
- Playwright (app-only spec): From template… in a folder, file content read from disk.

## Visual review

Owner (2026-12-11): the visual review (`cda-design-loop`) and an app-only conditional `test.skip`
are **decided per PR**, with no blanket waiver: if either cannot run, ask on that PR. Known gap on
the NixOS dev host: [[playwright-nixos-host]].
