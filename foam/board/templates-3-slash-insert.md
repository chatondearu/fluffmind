---
title: "feat(editor): /template inserts a template into the current note and merges its frontmatter"
status: ready
priority: P2
updated: 2026-12-12
blocked_by: [templates-2-new-from-template, media-4-embed-link-modes]
---

Epic: [[epic-templates]] · PRD [[../../prd/PRD-049-templates|PRD-049]] § 6 (insert), § 10 · Plan
[[../../plans/PLAN-049-templates|PLAN-049]] (T3). Size L. After T2 (reuses its palette `template`
mode, `expandTemplate`, `templatesOf`) and [[media-4-embed-link-modes]] (both edit
`slash-commands.ts`). The note's YAML text is kept by the server's save patch (PRD-049 D11,
guarded by [[note-frontmatter-lossless-save]]).

## What main has (checked 2026-12-12)

- `packages/editor-blocks/src/slash-commands.ts`: `filterSlashCommands(query, label, mode,
  canUpload)`; upload entries are offered from a host flag (`canUpload`), the pattern to follow.
- T2 ([[templates-2-new-from-template]], PR #278, re-checked 2026-12-12 on its branch): the raw
  template routes (PRD-049 D12) `GET /api/vaults/{vault}/templates/files` → `{ templates: [{ path,
  size }] }` and `…/templates/files/{*path}` → `{ path, text }` as written (`read` role, relayed to
  a remote vault), called through `useVaultRoute.ts` `templatesApi(vault, path?)`;
  `utils/templates.ts` `templatesOf(files)` (picker rows) and `expandTemplate(text, { title, now,
  locale })` (Obsidian `{{…}}` and Foam `$FOAM_…`, frontmatter included);
  `utils/daily-note.ts` `fromTemplate(text)` drops `foam_template` (and a frontmatter left
  empty); `utils/palette.ts` mode `template`, group `templates`. If #278 lands with other names,
  use what it merged.
- `NoteEditor.vue` keeps the frontmatter as a plain object (`frontmatter` ref, edited by
  `ShellNoteProperties` `v-model`) and saves it through `utils/note-source.ts`
  `buildNoteSourceFile`; in blocks mode the binary's `parser.rs` `patch_note_file` keeps unchanged
  keys as written and rewrites only changed, added or removed keys (a changed key loses its inline
  comment: [[note-frontmatter-source-fidelity]]).

## Goal

A writer types `/template`, picks one, and its body lands under the cursor while its frontmatter is
merged into the note's (owner T3, T4). Ships in v1 (PRD-049 D1, 2026-12-11).

## Scope

- `slash-commands.ts`: a `template` entry (keywords `snippet`, `insert`), offered when the host
  gives a templates callback (writers); not in "Turn into".
- `NoteEditor.vue` host: opens the palette's `template` mode (T2); on pick, `GET
  templatesApi(vault, path)` (the raw text, D12), `expandTemplate(text, { title: <the note's
  title>, now, locale })`, `fromTemplate` (drops `foam_template`), then splits frontmatter and
  body.
- Body: parsed to blocks (`mdast-to-blocks`) and inserted after the current block, replacing the
  `/template` line; focus at the end of the inserted blocks.
- Frontmatter: `mergeFrontmatter(noteYaml, templateYaml)` (pure, `yaml` `Document`, tests;
  PRD-049 D2, D3, 2026-12-11): keys missing from the note are appended in the template's order; on
  a key clash the template's value wins, except `title`, which stays the note's; two sequences →
  the note's items then the template's items not already there; `foam_template` never copied; the
  note's existing YAML text unchanged apart from the additions and replaced values (comments,
  quoting, order). Applied through the editor's frontmatter write path (the server's
  `patch_note_file` keeps the untouched keys) so it saves with the body in one autosave.
- Undo: one undo step restores body and frontmatter (or document the limit if the editor's history
  cannot hold the frontmatter: then a toast "Template inserted" with Undo).
- PRD-049 § 10 measured and written, status `shipped`; epic acceptance; `apps/web/AGENTS.md`, user
  guide (`/template`, merge rule), `CHANGELOG.md`.

## Acceptance

- [ ] `projects/plan.md` (`tags: [project]`, a comment line in its YAML) + `/template` → "Risks"
      (`tags: [risk]`, `owner: ""`, body `## Risks`): the file has `tags: [project, risk]`,
      `owner: ""`, the comment kept, `## Risks` under the cursor, nothing else changed.
- [ ] Note `status: draft`, `title: Plan`; template `status: review`, `title: Risks`: the note ends
      with `status: review`, `title: Plan`.
- [ ] `{{title}}` in the template's body becomes the note's title.
- [ ] A reader has no `/template`; a remote vault (write) works.
- [ ] `cda-design-loop` 375 / 768 / 1440 (see § Visual review); `pnpm lint`, `typecheck`, `test`
      green.

## Guard tests

- Vitest: `mergeFrontmatter` (add, template scalar wins, `title` kept, list union, flow and block
  lists, no frontmatter in the note, no frontmatter in the template, `foam_template`, comments
  kept); slash filtering (writer, reader).
- Playwright (app-only spec): `/template` into a note with frontmatter, file read from disk.

## Visual review

Owner (2026-12-11): the visual review (`cda-design-loop`) and an app-only conditional `test.skip`
are **decided per PR**, with no blanket waiver: if either cannot run, ask on that PR. Known gap on
the NixOS dev host: [[playwright-nixos-host]].
