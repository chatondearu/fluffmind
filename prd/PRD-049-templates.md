# PRD-049 — Note templates (Notion / Obsidian style)

- **Status**: shipped (T1–T3, 2026-12-12; owner requests, 2026-12-10: § 2; owner decisions, 2026-12-11, and assumptions: § 9)
- **GitHub**: none (board: [[../foam/board/epic-templates|epic-templates]])
- **Date**: 2026-12-10
- **Tags**: #product #editor #ui

## 1. Problem

Every new note starts as `# Untitled`. People coming from Notion and Obsidian keep templates
(meeting notes, project pages, book notes) and expect to start a note from one, or drop one into a
note they are writing. FluffMind only knows Foam's daily-note template (`.foam/templates/daily-note.md`,
"Today's note", `utils/daily-note.ts`).

## 2. Owner requests (2026-12-10)

| # | Request |
| - | ------- |
| T1 | **Storage**: a per-vault configurable templates folder, default `templates/`. |
| T2 | **Variables**: both Obsidian `{{title}}` / `{{date:YYYY-MM-DD}}` and Foam `${FOAM_TITLE}`-style. |
| T3 | **Usage**: on note creation (the tree root "+" and the row menu's "New note here" → "From template…") **and** a `/template` slash command that inserts a template into an existing note. |
| T4 | The template's frontmatter is **merged** into the note's frontmatter (merge rule: § 9, decisions D2 and D3, 2026-12-11). |

## 3. Goals

- [ ] Any note in the vault's templates folder is a template; no other setup.
- [ ] "From template…" (root "+", a folder row's menu) creates a note from a picked template, with
      its variables filled, and opens it.
- [ ] `/template` in a note inserts a picked template's body at the cursor and merges its
      frontmatter into the note's.
- [ ] Obsidian and Foam variables both work in the same template.
- [ ] The templates folder is a special folder: "Show special folders" (PRD-048) hides it from the
      tree.

## 4. Non-goals

- Templater-style scripting (`<% … %>`), prompts, cursors, or variables beyond § 6.
- Foam's `foam_template.filepath` to place the new note (the user picks the folder); the key is
  dropped as "Today's note" does. Foam's `.foam/templates/` folder as the templates folder (the
  index skips dot folders; "Today's note" keeps reading its one file).
- Excluding templates from search, the graph or backlinks (they are ordinary notes; a card if it
  turns out noisy).
- Templates per folder, template galleries, sharing templates between vaults.
- Board (Kanban) templates beyond copying the file as any template.

## 5. Users & scenarios

| Persona | Scenario |
| ------- | -------- |
| Notion user | Right-clicks `meetings` → "New note from template…" → "Meeting": `meetings/untitled.md` opens with `date: 2026-12-10`, `tags: [meeting]` and the agenda headings. |
| Obsidian user | Has `templates/Book.md` with `{{title}}` and `{{date:DD MMMM YYYY}}`; they expand ("Untitled", "10 December 2026" in English, "10 décembre 2026" in French). |
| Foam user | Has `${FOAM_DATE_YEAR}-${FOAM_DATE_MONTH}` in a template: expanded as in "Today's note". |
| Writer | In `projects/plan.md` (frontmatter `tags: [project]`) types `/template`, picks "Risks" (`tags: [risk]`, `owner:`): the Risks headings land under the cursor; frontmatter becomes `tags: [project, risk]` plus `owner:`. |
| Owner | Sets the templates folder to `meta/templates` in Settings → Vault. |

## 6. Requirements

### Server (card [[../foam/board/templates-1-folder-setting|T1]])

- [ ] A vault entry field `templates` in `fluffmind.toml` (vault-relative folder; absent = the
      default `templates`, inside the first content root when the vault has `content_roots`).
      Validated on start and on every edit: relative (a leading `/`, as in `/meta/templates`, is
      refused as absolute), no `..`, no dot segment, inside the content roots (ADR-012).
- [ ] `GET /api/vaults` gives each vault's resolved `templates` folder (like `roots`); a remote
      server's value is kept from its probe (RS2 stored vault list).
- [ ] Instance admins, the solo owner and vault owners can edit `templates`; anyone else gets 403.
      A new route, `PUT /api/vaults/{vault}/templates`, takes it from the vault `owner` role (admins
      and the solo owner included). `PUT /api/admin/vaults/{id}` accepts the field too (admins; the
      solo owner, as for the onboarding); the admin gate does not change. Settings → Vault edits it,
      with the default as placeholder.

### SPA (cards [[../foam/board/templates-2-new-from-template|T2]], [[../foam/board/templates-3-slash-insert|T3]])

- [ ] **Templates** = the `.md` files under the vault's `templates` folder, indexed or not (§ 9
      D12): `GET /api/vaults/{vault}/templates/files` → `{ templates: [{ path, size }] }` (the note
      walk's rules: content roots, no symlink, no dot segment; sorted by path, at most 1 000), and
      `GET …/templates/files/{*path}` → `{ path, text }` as written (inside the folder only, no
      symlink followed, over 1 MiB refused). Both need the `read` role, open to a device
      credential and relayed to a remote vault; an older remote gives the picker "This server is
      too old for templates".
- [ ] **Variables** (one pure function `expandTemplate(text, { title, now, locale })`, tests):
      - Obsidian: `{{title}}`, `{{date}}` (`YYYY-MM-DD`), `{{time}}` (`HH:mm`), `{{date:FORMAT}}`,
        `{{time:FORMAT}}` with the moment tokens `YYYY YY MMMM MMM MM M DD D Do dddd ddd HH H hh h
        mm ss A a WW W X` and `[literal]` text; month and day names in the app's locale (EN/FR);
      - Foam: `$NAME` and `${NAME}` for `FOAM_TITLE`, `FOAM_SLUG`, `FOAM_DATE_*` (reuse
        `utils/daily-note.ts` `foamVariables` / `expandFoamVariables`, with the title passed in),
        `FOAM_SELECTED_TEXT` → empty; snippet tabstops `$1`, `${1:default}` → their default or
        empty;
      - unknown names stay as written; a variable inside the frontmatter is expanded too.
- [ ] **New from template** (T2): "From template…" as the third item of the root "+" menu
      ([[../foam/board/tree-root-new-menu|tree-root-new-menu]]) and "New note from template…"
      after "New note here" in a folder row's menu → the palette in a `template` mode (templates by
      file name, § 9 D8, filtered as typed; empty state "No templates in <folder>/" with a hint) → creates
      `untitled` (`untitled-2`, …) in that folder with the expanded template as its whole content,
      `foam_template` dropped, and opens it. A `title` in the template's frontmatter is copied: the
      new note has none (§ 9 D7). `{{title}}` / `FOAM_TITLE` = "Untitled" (localised),
      as "New note" writes today.
- [ ] **Insert** (T3): `/template` (writers) opens the same picker; the template's body (after its
      frontmatter) is inserted as blocks after the current line (replacing the `/template` line);
      its frontmatter is merged into the note's (rule below). The note's own frontmatter text stays
      as written apart from the additions and the values the template replaces (lossless,
      `NoteProperties` YAML document). `{{title}}` = the note's title. A note with a title skips
      the template's leading `# ` heading (§ 9 D14).
- [ ] **Frontmatter merge** (new note and `/template` alike): a key missing from the note is added
      (template order, after the note's keys); on a key clash the template's value wins, except
      `title`, which stays the note's (a note without one takes the template's, § 9 D13), and two lists, which become the note's items then the
      template's new ones; `foam_template` is never copied.
- [ ] The templates folder is a special folder for "Show special folders" (PRD-048 MR2).
- [ ] Remote vaults: templates and `/template` work (notes API relayed); creation follows the
      vault's write rights.
- [ ] i18n EN/FR; `DESIGN.md` for the palette's `template` mode and the menu items.

## 7. Related project memory

- PRDs: [[PRD-044-ui-redesign|PRD-044]] (decision 7: Foam daily template), [[PRD-047-tree-move|PRD-047]]
  (row menu, D1a), [[PRD-048-media-rework|PRD-048]] (special folders).
- ADRs: [[../foam/decisions/ADR-012-workspace-content-roots|ADR-012]] (content roots),
  [[../foam/decisions/ADR-021-rust-core-single-binary|ADR-021]] (vault entries in `fluffmind.toml`),
  [[../foam/decisions/ADR-025-remote-servers-local-proxy|ADR-025]] (remote probe).
- Code: `apps/web/app/utils/daily-note.ts`, `utils/note-properties.ts`, `utils/tree-menu.ts`,
  `utils/palette.ts`, `composables/useShell.ts` (`newNote`), `packages/editor-blocks/src/slash-commands.ts`;
  `crates/fluffmind-server/src/config.rs` (`VaultEntry`, `check_roots`), `api.rs` (`/api/vaults`,
  admin vaults), `remote.rs` (stored vault list).

## 8. What exists today (2026-12-10)

- "Today's note" reads `.foam/templates/daily-note.md` (`GET /api/daily-template`) and expands
  Foam `$FOAM_*` / `${FOAM_*}` variables (`utils/daily-note.ts`).
- "New note" / "New note here" create `untitled` with `# Untitled`.
- No templates folder, no `{{…}}` variables, no `/template`.

## 9. Decisions and assumptions

### Owner decisions (2026-12-11)

| # | Decision |
| - | -------- |
| D1 | The `/template` slash command (insert a template into an existing note) ships in v1. |
| D2 | The template's frontmatter is merged into the note's, for a new note and for `/template`. On a key clash the template's value wins, except `title`, which stays the note's. |
| D3 | A list key present in both is united: the note's items first, then the template's new ones. |
| D4 | Instance admins, the solo owner and vault owners can edit the templates folder. |
| D5 | A templates folder with a leading `/` (`/meta/templates`) is refused as absolute. |
| D6 | Vault owners (admins and the solo owner included) edit it through a new route, `PUT /api/vaults/{vault}/templates`. The admin route accepts the field too; the admin gate does not change. |
| D7 | A new note from a template gets the template's `title` when the note has none. |

### Owner decisions (2026-12-12, T2/T3 preparation)

| # | Decision |
| - | -------- |
| D8 | The template picker labels each template by its file name without `.md`, its path as caption, sorted by file name (a template's indexed title is often `{{title}}`). |
| D9 | The tree root "+" keeps its name "Add a note to the root" / "Ajouter une note à la racine" with the third item "From template…". |
| D10 | A note save keeps its frontmatter text (comments, quoting, list style) in a separate card, [[../foam/board/note-frontmatter-lossless-save|note-frontmatter-lossless-save]], before T3; T3 keeps its "comment kept" acceptance. |
| D11 | (2026-12-12, #272 option (c)) The server already keeps a blocks-mode save's frontmatter as written (`parser.rs` `patch_note_file`, unchanged keys byte for byte); `note-frontmatter-lossless-save` closes as an e2e guard test and no longer blocks T3. Markdown mode's rebuilt YAML and a changed key's lost inline comment / list style go to [[../foam/board/note-frontmatter-source-fidelity|note-frontmatter-source-fidelity]] (backlog). |
| D12 | (2026-12-12) The server gets two read routes for the raw template text (supersedes § 6 "no new route"): a template may hold unquoted variables in its frontmatter (`date: {{date}}`, as in Obsidian), which the YAML parser refuses, so the index skips it, and `GET /api/notes/{id}` returns parsed frontmatter, not the file text. |
| D13 | (2026-12-12, maintainer, PR #286) `/template` into a note with **no** `title` key copies the template's `title` (as D7); a note with one keeps it (D2). |
| D14 | (2026-12-13, maintainer, PR #289) `/template` into a note that already has a title drops the template body's first line when it is a `# ` heading (and the blank lines after it): a template starting `# {{title}}` / `# $FOAM_TITLE` no longer repeats the note's title. A note without a title keeps it. |
| D15 | (2026-12-13, owner, beta.7) A YAML timestamp in frontmatter (`date: 2026-12-12`, `2026-12-12 10:00`) is answered **as written** by the server (its source text, as `title` already is), not as js-yaml 3's ISO string; parity `--update` and a known difference in `scripts/parity/README.md`. Card [[../foam/board/note-property-date-display|note-property-date-display]]. |
| D16 | (2026-12-13, owner) Every named create (`createNote`, `todaysNote`, the missing-note page's Create) that gets a 409 on a file the binary does not serve shows an error toast naming the file ("exists but cannot be read: fix its frontmatter"), no navigation. Card [[../foam/board/named-create-unlisted-file|named-create-unlisted-file]]. |
| D17 | (2026-12-13, owner, D11 follow-up) Split in two cards: the server patch keeps a **changed** key's inline comment and flow/block list style ([[../foam/board/note-frontmatter-patch-style|note-frontmatter-patch-style]]); Markdown mode shows the file's frontmatter text from a raw field on the UI note read only (`/core/v1` and parity untouched) and saves the text it shows, which the server checks parses and writes as typed ([[../foam/board/note-frontmatter-source-fidelity|note-frontmatter-source-fidelity]]). |

### Assumptions (planner, 2026-12-10; open to the owner's review, none blocks a card)

A1 (frontmatter merge) and A4 (merge rule) were replaced by D2 and D3.

| # | Assumption |
| - | ---------- |
| A2 | The templates folder is a vault entry field (shared by every member, like the vault's name), not a per-user setting. |
| A3 | A new note from a template is named like "New note" (`untitled`, …); the title comes from the template's heading or frontmatter, else the file name. No name prompt. |
| A5 | Obsidian month / day names follow the app's locale; Foam variables keep Foam's English defaults (as "Today's note"). |
| A6 | Templates stay ordinary notes (search, graph, backlinks). |

## 10. Success metrics

- A note created from a template in two clicks plus a pick (root "+" → From template… → Enter).
- `/template` into a note with frontmatter: only the inserted blocks, the added keys, replaced
  values and list items differ on disk (e2e reads the file).
- Every variable form in § 6 covered by `expandTemplate`'s tests.

Measured (T3, 2026-12-12): new note from a template = root "+" → From template… → Enter (two
clicks and a pick; `e2e/parity/tree-move.spec.ts`, the T2 test). `/template` into
`projects/plan.md` (a comment line, `tags`, `status`, `title`): the e2e reads the file; the comment
and `title` lines stay byte for byte, `status` is replaced, `owner: ""` appended, `tags` holds
`project, risk` and the body gains `## Risks` under the line, nothing else. Known difference
(D11, [[../foam/board/note-frontmatter-source-fidelity|note-frontmatter-source-fidelity]]): a
changed list is written in block style (`tags:` + `- item` lines), not `[project, risk]`. Every
variable form: `apps/web/app/utils/templates.test.ts`. Undo: no editor history, so a toast's
**Undo** (the card's fallback) removes the inserted blocks and the merged keys.

## 11. Implementation pointer

Plan: [[../plans/PLAN-049-templates|PLAN-049]]. Cards on [[../foam/board/epic-templates|epic-templates]]:
T1 folder setting → T2 new from template → T3 `/template` insert.
