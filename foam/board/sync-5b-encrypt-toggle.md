---
title: "feat(server,web): turn encryption on or off on an existing sync target"
status: backlog
priority: P2
updated: 2026-12-14
blocked_by: [sync-5-age-encryption]
---

Epic: [[epic-sync-modules]] · PRD [[../prd/PRD-050-sync-backends|PRD-050]] § Open questions (T1) ·
ADR [[../decisions/ADR-031-modules-and-sync-engine|ADR-031]] § 4. Size S–M (depends on T1).
Deferred from [[sync-5-age-encryption]]: the owner has not decided what a toggle does with the
remote copy in the old form.

## Goal

An owner turns `encrypt` on or off on a saved target; after a confirm the remote copy is
re-uploaded in the new form (ADR-031 § 4), as T1 decides.

## Scope

- Blocked until the owner answers T1 (a: re-upload then delete the old-form copies the target had
  synced; b: leave them; c: keep the toggle refused).
- Lift the 409 `encrypt-toggle` of `PATCH …/targets/{id}` and the disabled checkbox of a saved
  target (`SyncTarget.vue`); a confirm dialog before the save says it re-uploads everything.

## Acceptance

- [ ] T1 answered and recorded in PRD-050 § Decisions.
- [ ] A toggle re-uploads after a confirm; no plain copy lingers after turning encryption on (if
      T1 = a); `cargo test` covers it through the `folder` backend.
