---
title: "epic: note templates (templates folder, Obsidian and Foam variables, new from template, /template)"
status: backlog
priority: P2
updated: 2026-12-10
---

PRD: [[../../prd/PRD-049-templates|PRD-049]] · Plan: [[../../plans/PLAN-049-templates|PLAN-049]] ·
No new ADR (one vault entry field, client-side templating).

## Goal

Notion / Obsidian-style templates: notes in a per-vault templates folder (default `templates/`),
Obsidian `{{…}}` and Foam `${FOAM_*}` variables, "From template…" on note creation and `/template`
inside a note, with the template's frontmatter merged (owner requests T1–T4, 2026-12-10).

## Gate

Owner requests recorded in PRD-049 § 2 (2026-12-10). Planner assumptions A1–A6 in PRD-049 § 9
(A1: "33 oui" read as yes to the frontmatter merge) are open to the owner's review and block no
card. Dispatched after [[epic-media]] (owner order: long names, root "+", media, templates).

## Slices, in order

| # | Card | Size | Blocked by | Side |
| - | ---- | ---- | ---------- | ---- |
| T1 | [[templates-1-folder-setting]] | S | [[media-1-server-folder-uploads-file-moves]] | server + Settings → Vault |
| T2 | [[templates-2-new-from-template]] | M | T1, [[tree-root-new-menu]], [[media-2-tree-files]] | SPA (variables, picker, menus) |
| T3 | [[templates-3-slash-insert]] | M | T2, [[media-4-embed-link-modes]] | editor (`/template`, frontmatter merge) + metrics + docs |

The cross-epic blocks order the work and keep the shared files (`config.rs` / `api.rs`,
`tree-menu.ts`, `slash-commands.ts`) out of two PRs at once.

## Acceptance

- [ ] T1–T3 `done`.
- [ ] PRD-049 § 10 measured and written in the PRD (T3; PRD `shipped`).
- [ ] Root `AGENTS.md`, `apps/web/AGENTS.md`, user guide, `CHANGELOG.md` updated.

## Deferred work

_(none yet)_
