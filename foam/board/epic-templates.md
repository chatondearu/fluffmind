---
title: "epic: note templates (templates folder, Obsidian and Foam variables, new from template, /template)"
status: in-progress
priority: P2
updated: 2026-12-12
---

PRD: [[../../prd/PRD-049-templates|PRD-049]] · Plan: [[../../plans/PLAN-049-templates|PLAN-049]] ·
No new ADR (one vault entry field, one vault-owner route to edit it,
`PUT /api/vaults/{vault}/templates`, client-side templating).

## Goal

Notion / Obsidian-style templates: notes in a per-vault templates folder (default `templates/`),
Obsidian `{{…}}` and Foam `${FOAM_*}` variables, "From template…" on note creation and `/template`
inside a note, with the template's frontmatter merged (owner requests T1–T4, 2026-12-10).

## Gate

Owner requests recorded in PRD-049 § 2 (2026-12-10), owner decisions D1–D7 in § 9 (2026-12-11:
`/template` in v1, frontmatter merge rule, who edits the templates folder and through which
route). Planner assumptions A2,
A3, A5, A6 (§ 9) are open to the owner's review and block no card. Dispatched after
[[epic-media]] (owner order: long names, root "+", media, templates).

## Slices, in order

| # | Card | Size | Blocked by | Side |
| - | ---- | ---- | ---------- | ---- |
| T1 | [[templates-1-folder-setting]] | M | — | server + Settings → Vault |
| T2 | [[templates-2-new-from-template]] | L | T1, [[tree-root-new-menu]], [[media-2-tree-files]] | SPA (variables, picker, menus) |
| T2b | [[note-frontmatter-lossless-save]] | S | — | e2e guard (the server already keeps the YAML text; D11) |
| T3 | [[templates-3-slash-insert]] | L | T2, [[media-4-embed-link-modes]] | editor (`/template`, frontmatter merge) + metrics + docs |

The cross-epic blocks order the work and keep the shared files (`config.rs` / `api.rs`,
`tree-menu.ts`, `slash-commands.ts`) out of two PRs at once. T2b (found 2026-12-12)
turned out done on the server (`patch_note_file`); it closed as a guard test and no longer blocks T3
(PRD-049 D11).

## Acceptance

- [ ] T1–T3 and T2b `done`.
- [x] PRD-049 § 10 measured and written in the PRD (T3; PRD `shipped`).
- [x] Root `AGENTS.md`, `apps/web/AGENTS.md`, user guide, `CHANGELOG.md` updated.

## Deferred work

- [[note-frontmatter-source-fidelity]] (ready, P2, beta.7): Markdown mode shows and saves the
  file's real YAML. Left over from T2b, which closed as a guard test (PRD-049 D11, 2026-12-12; D17).
  - Follow-up [[board-markdown-source-fidelity]] (review, P2, beta.7): the same for a board's
    Markdown mode (review of PR #302).
- [[note-frontmatter-patch-style]] (ready, P2, beta.7): a changed key keeps its inline comment and
  list style (split from the card above, PRD-049 D17, 2026-12-13).
- [[note-property-date-display]] (ready, P2, beta.7): an unquoted `date:` shows as an ISO timestamp
  in the properties (seen in PR #289; PRD-049 D15).
- [[named-create-unlisted-file]] (ready, P2, beta.7): a named create (link, palette "Create",
  today's note) onto a file the index cannot read still opens a 404; PR #289 fixed "New note" /
  "From template…" only (PRD-049 D16).
