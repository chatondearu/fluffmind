---
title: "feat(web): a welcome banner shows the default vault and how to rename it or add another"
status: in-progress
priority: P2
updated: 2026-12-13
blocked_by: []
---

Follow-up of [[ui-redesign-8-lock-onboarding]] and [[rust-core-default-vault]] (shipped, #194).
Epic: [[epic-ui-redesign]] · PRD [[../../prd/PRD-044-ui-redesign|PRD-044]] decision 9. Size S.
Release: 2.0.0-beta.7.

## Today

A fresh install already has vault `notes` (`config::ensure_default_vault`), and `/` opens it
(`pages/index.vue`): the onboarding (`pages/onboarding.vue`) shows only with no vault or from "Add
vault…", so it never forces a creation. What is missing is telling the owner where their notes
live and how to rename the vault or add another. Settings → Vault already renames (a rename must
send the whole entry, `PUT /api/admin/vaults/{id}`, as `pages/settings/vault.vue` does).
`GET /api/vaults` has no `path`; `GET /api/admin/vaults` has it. The server cannot tell an
untouched install from an edited one (`[setup] default_vault = false` is written with the vault).
The prototype has no such state.

## Decisions (owner, 2026-12-13)

- **D2.1 (a)** A dismissible welcome banner on the vault home: the vault's name and folder path,
  "Rename" (→ Settings → Vault) and "Add vault" (→ the onboarding add flow).
- **D2.2 (a)** The dismissal is remembered per browser (localStorage, guarded); no server state.
- **D2.3 (a)** Shown to the solo owner and team admins (`canAddVault`); a team non-admin sees
  nothing.

## Acceptance

- [x] On a fresh data dir, the vault home shows the banner with `notes` and its folder; Rename and
      Add vault lead where decided; dismissing hides it for good in that browser; `/` keeps opening
      the vault.
- [x] Never shown to a team non-admin or an open instance that cannot edit vaults.
- [x] The empty-state onboarding stays for an instance with no vault.
- [x] i18n EN + FR, a11y as UI-8 (keyboard dismiss, labelled region), `DESIGN.md` tokens; a unit
      test for the show / hide predicate; an app-only `e2e/parity` test (no prototype state, listed
      as app-only); `cda-design-loop` at 375 / 768 / 1440.

## Overlaps

None with the other beta.7 cards.
