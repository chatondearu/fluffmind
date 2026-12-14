---
title: "feat(web): Settings → Vault tab strip with a Synchronisation tab holding Git and GitHub"
status: review
priority: P1
updated: 2026-12-14
---

Epic: [[epic-sync-modules]] · PRD [[../prd/PRD-050-sync-backends|PRD-050]] § UI sketch (B9a) ·
Plan [[../plans/PLAN-050-sync-backends|PLAN-050]] (sync-0). Size S. PRD-050 Q7a (2026-12-13): no
Agents tab, the Vault page keeps its Agents block.

## Goal

Settings → Vault becomes a tab strip (General · Synchronisation); the Git snapshots block and
`SettingsVaultGithub` move into Synchronisation unchanged.

## Scope

- `DESIGN.md` first if the tab strip needs a pattern not already used by Settings → Team's tabs.
- `pages/settings/vault.vue`: tabs; General keeps name, folder, content roots, templates, special
  folders, remove. Synchronisation holds the Git snapshots radio, status, Snapshot now and
  `components/settings/VaultGithub.vue`, same components, same routes, same behaviour.
- The tab is in the URL (query or hash) so a link opens it (sync-4 and the shell status dot link
  there).
- Remote vault: unchanged (`SettingsRemoteVault` only).
- Mobile: tabs scroll horizontally; primary controls at the bottom (`DESIGN.md` § Responsive).
- i18n EN/FR for the tab labels.

## Acceptance

- [x] Settings → Vault shows General and Synchronisation tabs; General has every field it had except
      the Git block; Synchronisation has the Git block and the GitHub panel, behaving as before
      (Snapshot now, clone, deploy key, Check now).
- [x] The Agents block stays on the Vault page as today; the strip has no Agents tab (Q7a).
- [x] A link to the Synchronisation tab opens it after a reload (`/settings/vault?tab=sync`).
- [x] No server change; no route changes.
- [x] `cda-design-loop` 375 / 768 / 1440, both themes; `pnpm lint`, `typecheck`, `test` green.

## Guard tests

- Playwright (app-only spec, not a parity checklist item: the prototype has no sync tab): the
  existing GitHub / Git snapshot e2e paths updated to open the Synchronisation tab and still pass on
  the `app` target.
