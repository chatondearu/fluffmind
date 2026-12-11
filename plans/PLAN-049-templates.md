# PLAN-049 — Note templates

- **Status**: draft
- **PRD**: [[../prd/PRD-049-templates|PRD-049]]
- **GitHub**: none (board: [[../foam/board/epic-templates|epic-templates]])
- **Date**: 2026-12-10

## Summary

Notes in a per-vault templates folder (default `templates/`) are templates. "From template…" creates
a note from one; `/template` inserts one into the current note and merges its frontmatter. Obsidian
`{{…}}` and Foam `$FOAM_*` variables both expand.

## Constraints (from ADRs)

| ADR | Constraint |
| --- | ---------- |
| [[../foam/decisions/ADR-012-workspace-content-roots|ADR-012]] | The templates folder sits inside the content roots; the default lives in the first one. |
| [[../foam/decisions/ADR-021-rust-core-single-binary|ADR-021]] | Vault entries live in `fluffmind.toml`, edited with `toml_edit` (comments kept). `templates` is editable by instance admins, the solo owner and vault owners (PRD-049 § 9 D4, 2026-12-11). |
| [[../foam/decisions/ADR-025-remote-servers-local-proxy|ADR-025]] | A remote vault's metadata comes from its probe and the stored list. |
| [[../foam/decisions/ADR-029-attachments-next-to-notes|ADR-029]] § 5 | The templates folder is a special folder (hidden with "Show special folders" off). |

No new ADR: one vault entry field, client-side templating, no storage change. The one new route
(`PUT /api/vaults/{vault}/templates`, PRD-049 § 9 D6, 2026-12-11) uses the existing vault `owner`
role.

## Scope

### In scope

PRD-049 § 6, in three cards.

### Out of scope

PRD-049 § 4.

## Technical approach

- **T1 server** — `config.rs`: `VaultEntry.templates: Option<String>`, a leading `/` refused as
  absolute (never stripped, unlike `normalize_content_roots`), a trailing `/` dropped, checked (no
  `..`, no dot segment, inside the roots); a resolved default. `api.rs`: `/api/vaults` adds `templates`; admin vault edit
  accepts it; new `PUT /api/vaults/{vault}/templates` for the vault `owner` role (D4, D6; class in
  `server.rs::need`). `remote.rs`: keep it in the stored vault list. SPA: `VaultInfo.templates`,
  Settings → Vault field.
- **T2 SPA** — `utils/templates.ts`: `templatesOf(notes, folder)`, `expandTemplate(text, ctx)`
  (Obsidian tokens + `daily-note.ts` Foam helpers, generalised to take a title), `fromTemplate(text)`
  (drops `foam_template`, as `dailyNote`); palette `template` mode; `rowMenu` items
  (`newFromTemplate` for folders and the root menu); `useShell().newNote(vault, folder, content?)`.
  Special-folder predicate gains the templates folder.
- **T3 editor** — slash entry `template` (writers) → host callback (like the files host) → palette
  → `mergeFrontmatter(noteYaml, templateYaml)` (pure, YAML document, tests; PRD-049 § 9 D2, D3:
  template wins except `title`, lists united) applied through `NoteProperties`' write path, body
  parsed to blocks and inserted after the current block. In v1 (D1).

## Tasks

- [ ] [[../foam/board/templates-1-folder-setting|T1]] templates folder setting (server + Settings → Vault).
- [ ] [[../foam/board/templates-2-new-from-template|T2]] variables, picker, "From template…" in the root "+" and folder menus.
- [ ] [[../foam/board/templates-3-slash-insert|T3]] `/template` insert with frontmatter merge; metrics; docs.

## Risks & mitigations

| Risk | Mitigation |
| ---- | ---------- |
| Moment-format parsing drifts from Obsidian | A fixed token table with tests per token; unknown letters kept literally. |
| `{{` in a code block of a template gets expanded | Accepted (Obsidian does the same); documented. |
| Frontmatter merge rewrites the note's YAML style | Edit through the YAML `Document` (keeps comments and order), touch only added and replaced keys; round-trip test. |
| Templates show up in search and graph | Assumption A6; a follow-up card if the owner wants them excluded. |

## Test plan

- [ ] `cargo test`: config parse / check of `templates`, `/api/vaults` field, admin edit, owner
      route (rights), remote stored list.
- [ ] Vitest: `expandTemplate` (every token, `[literal]`, Foam braced / bare / tabstops, unknown),
      `mergeFrontmatter` (add, template wins, `title` kept, list union, `foam_template`),
      `templatesOf`, `rowMenu`.
- [ ] Playwright (app-only spec): From template… at the root and in a folder; `/template` into a
      note with frontmatter (file read from disk).

## Verification

- [ ] `pnpm lint`, `pnpm typecheck`, `pnpm test`; `cargo fmt --check`, `clippy -D warnings`,
      `cargo test`
- [ ] `cda-design-loop` 375 / 768 / 1440 on T2 and T3
- [ ] Root `AGENTS.md` (vault entry field), `apps/web/AGENTS.md`, user guide
      `apps/docs/guide/templates.md`, `CHANGELOG.md`; PRD-049 § 10 measured, status `shipped`
