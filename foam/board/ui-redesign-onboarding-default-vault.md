---
title: "feat(web): onboarding shows the default vault instead of forcing a creation"
status: backlog
priority: P2
updated: 2026-12-08
blocked_by: [rust-core-default-vault]
---

Follow-up of [[ui-redesign-8-lock-onboarding]] and [[rust-core-default-vault]] (size **S**). Epic: [[epic-ui-redesign]].

## Goal

A fresh install already has vault `notes` (`/vaults/notes` in the image, `~/Documents/FluffMind/notes` on a laptop), so the first-vault onboarding (UI-8, `pages/onboarding.vue`) never forces a creation: the first visit shows that vault (name, path) with a way to rename it or add another.

## Acceptance

- [ ] With only the default vault `notes`, the first visit offers to rename it (`PUT /api/admin/vaults/notes` with `name`) or add another vault; `/` keeps opening the vault.
- [ ] The empty-state onboarding stays for an instance with no vault (`FLUFFMIND_DEFAULT_VAULT` empty, the default folder could not be created, or every vault removed).
- [ ] i18n EN/FR, a11y as UI-8; a parity test or an `e2e/parity` note if the prototype has no such state.
