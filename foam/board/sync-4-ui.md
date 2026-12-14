---
title: "feat(web): Synchronisation tab targets (status, forms, Test connection, Sync now, Conflicts)"
status: in-progress
priority: P1
updated: 2026-12-14
blocked_by: [sync-0-settings-tab, sync-1-engine, sync-2-webdav]
---

Epic: [[epic-sync-modules]] · PRD [[../prd/PRD-050-sync-backends|PRD-050]] § UI sketch (B2a, B3a,
B6a, B9a) · Plan [[../plans/PLAN-050-sync-backends|PLAN-050]] (sync-4). Size M. PRD-050 Q6a
(2026-12-13): writers and up see status and conflicts. Blocked by sync-2: the `folder` test backend
is never shipped, so the browser runs (Playwright, `cda-design-loop`) need the WebDAV module and its
CI container.

## Goal

From Settings → Vault → Synchronisation a vault owner adds a WebDAV or S3 target, tests it, runs it,
and writers and up see its status and resolve its conflicts.

## Scope

- `DESIGN.md` first: status row, target sub-section, conflicts list, if no existing pattern fits.
- Overview: Git + each target (status dot, mode, last run, counts, Sync now).
- "+ Add a target": kinds of the vault's enabled modules; a kind refused by the one-two-way-source
  rule shows why ("This vault already syncs two ways with GitHub").
- Target sub-section: `SchemaForm` (modules-0), mode, interval, Test connection, Remove; secrets as
  `(set)` + Change.
- Conflicts list: original and copy, Open each; first-run dry-run summary and mass-delete confirm
  dialogs; `signed-out` / `forbidden` with a Fix link to the form.
- Shell status dot summarises Git and targets and links to the tab; live updates from SSE `sync`.
- Roles: owners configure; writers and up see status and conflicts (Q6a); remote vaults show
  nothing here.
- Mobile: Sync now and Add a target at the bottom (`DESIGN.md` § Responsive). i18n EN/FR.

## Acceptance

- [ ] Add a WebDAV target against the CI WebDAV container, Test connection, save, Sync now: status
      updates live; a conflict shows in the list and opens both notes.
- [ ] A second two-way target is offered disabled with the reason; a backup target is allowed.
- [ ] A writer sees status and conflicts and no form; a reader sees neither (Q6a); a secret is never
      shown.
- [ ] `cda-design-loop` 375 / 768 / 1440, both themes, on a binary with the WebDAV module enabled;
      `pnpm lint`, `typecheck`, `test` green. It includes the `webdav` schema form (`SchemaForm`
      with url, folder, user, password): sync-2 ran the loop on the two Modules pages, where no
      page mounts `SchemaForm` yet (deferred from sync-2).

## Guard tests

- Vitest: status summary helper, add-target availability per the one-source rule, role gating.
- Playwright (app-only spec, WebDAV container): add target, Sync now, conflict listed (the full
  two-side run is sync-6).
