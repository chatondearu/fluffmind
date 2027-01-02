---
title: "fix(server,web): removing a vault erases its sync passwords and encryption key"
status: ready
priority: P2
updated: 2027-01-02
---

Epic: [[epic-android]] · found by [[android-8-privacy-docs]] (maintainer, 2027-01-02: erase them).

## Goal

Removing a vault leaves none of its sync secrets behind.

## Today

Removing a vault deletes its entry, grants, pins, agent tokens and public links (`team.rs::forget_vault`). Its rows
in `sync_credential` and `sync_key` stay in `fluffmind.db`, in plain, with no screen left to delete them.

## Scope

- Removing a vault erases its sync passwords and secret keys and its encryption key.
- The confirm warns, when the vault has an encryption key, that **a key not saved elsewhere is lost** and the
  encrypted data on the remote becomes **unreadable**.
- The files stay (O27). Adding the same name again brings the notes back, not the secrets.
- Update the privacy policy (EN, FR: § Deleting your data) and `apps/docs/guide/android.md`, which describe
  today's behaviour.

## Acceptance

- [ ] After a removal, no credential or key of the vault is left in `fluffmind.db`; another vault's stay.
- [ ] A vault added again under the same id has no secret and no key.
- [ ] Browser check: the confirm shows the key warning for a vault with a key, not for one without; strings through
      i18n.
