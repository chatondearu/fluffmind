---
title: "feat(web): note History panel (preview, diff, restore) and retention setting"
status: in-progress
priority: P1
updated: 2026-12-21
github_issue: 372
blocked_by:
  - history-2-api-restore
  - history-3-trash-api
---

Epic: [[epic-note-history]] · PRD [[../prd/PRD-054-note-history-and-trash|PRD-054]] (F10, F8) ·
Plan [[../plans/PLAN-054-note-history-and-trash|PLAN-054]] § hist-4. Size L.

## Goal

From a note, see who changed it and when, read or compare an old version and restore it.

## Scope

- Note menu "History" + palette "Show history": side panel (desktop) / bottom sheet (mobile),
  versions grouped by day (author, via chip, time, "Restored" label).
- Read-only preview; "Compare with current" line diff (`utils/line-diff.ts`, small Myers diff, no
  new dependency, Vitest table; no diff over 1 MiB).
- Restore: confirm, editor flush, `expectedContentHash`, reload; 409 shown as the editor's
  conflict; hidden for `read`.
- Owners: "Delete this version" and "Clear history" (confirm; H8 b).
- A remote vault whose `server.history` is not `true` (older server) shows no History entry
  (the flag ships with [[history-3-trash-api]]).
- Settings → Vault → History: retention (30 / 90 / 365 days / Unlimited / custom), owners only.
- i18n EN + FR, DESIGN.md tokens, mobile primary controls at the bottom.

## Acceptance

- [ ] App-only e2e `e2e/parity/history.spec.ts` (target guard per `AGENTS.md`): two sessions →
      two versions, preview, diff, restore, an owner deletes a version and clears history, a
      `read` member sees no Restore, retention saved.
- [ ] Vitest: line diff table, grouping helpers.
- [ ] `cda-design-loop` at 375 / 768 / 1440; `pnpm lint`, `typecheck`, `test` green.
- [ ] Anything not shipped gets a card on [[epic-note-history]] § Deferred work in the same PR.
