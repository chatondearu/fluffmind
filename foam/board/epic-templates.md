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
| T2b | [[note-frontmatter-lossless-save]] | M | — | SPA (the save keeps the note's YAML text) |
| T3 | [[templates-3-slash-insert]] | L | T2, T2b, [[media-4-embed-link-modes]] | editor (`/template`, frontmatter merge) + metrics + docs |

The cross-epic blocks order the work and keep the shared files (`config.rs` / `api.rs`,
`tree-menu.ts`, `slash-commands.ts`) out of two PRs at once. T2b (found 2026-12-12) is a
prerequisite of T3's "frontmatter text unchanged" acceptance: today every save rebuilds the YAML.
T2 and T2b touch different files and can run in parallel.

## Acceptance

- [ ] T1–T3 and T2b `done`.
- [ ] PRD-049 § 10 measured and written in the PRD (T3; PRD `shipped`).
- [ ] Root `AGENTS.md`, `apps/web/AGENTS.md`, user guide, `CHANGELOG.md` updated.

## Deferred work

_(none yet)_
