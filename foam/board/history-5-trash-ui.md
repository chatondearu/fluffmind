---
title: "feat(web): Recently deleted view, restore and delete permanently"
status: in-progress
priority: P1
updated: 2026-12-22
github_issue: 373
blocked_by:
  - history-3-trash-api
  - history-4-history-ui
---

Epic: [[epic-note-history]] · PRD [[../prd/PRD-054-note-history-and-trash|PRD-054]] (QH3, F6, F7,
F10) · Plan [[../plans/PLAN-054-note-history-and-trash|PLAN-054]] § hist-5. Size M.

## Goal

A per-vault Recently deleted view brings back any note, folder or file deleted in FluffMind.

## Scope

- Sidebar footer entry + palette "Recently deleted" → `pages/v/[vault]/trash.vue`: entries
  newest first (kind, path, by, when, files / size), preview (note text, image), Restore (a toast
  names where it landed, "restored as …" when auto-renamed; no dialog, H4 b'), Delete permanently
  and Empty trash (writers, confirm; H3 b).
- The tree's delete confirm says the item goes to Recently deleted; a `413 too-large-for-trash`
  offers "Delete permanently" (second confirm).
- Live refresh on `reason: "trash"`.
- A remote vault whose `server.history` is not `true` (older server): no Recently deleted entry,
  and the delete confirm keeps "cannot be undone" (ADR-036 § 11). A `file` entry previews as a
  download.
- Wrap-up: `apps/docs/guide/history.md`, root `AGENTS.md` paragraph, ADR-036 `accepted`, PRD-054
  `shipped`, `CHANGELOG.md`.

## Acceptance

- [ ] App-only e2e `e2e/parity/trash.spec.ts`: delete a note and a folder with an image → listed
      → restored with history; taken path → `(restored)` name shown; a writer empties; a `read`
      member sees no Restore / Delete.
- [ ] EN + FR, DESIGN.md tokens, `cda-design-loop`; `pnpm lint`, `typecheck`, `test` green.
- [ ] Anything not shipped gets a card on [[epic-note-history]] § Deferred work in the same PR.
