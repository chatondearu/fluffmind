---
title: "docs(android): study CI or dedicated app signing without losing the key"
status: backlog
priority: P2
updated: 2027-01-01
---

Epic: [[epic-android]] · [[../decisions/ADR-038-android-release-signing|ADR-038]]

## Goal

Say whether the APK could be signed in CI or on a dedicated device instead of the maintainer's machine, without any
risk of losing the app signing key. For now the key stays local (maintainer, 2027-01-01): one
`android-signing.mjs release` command per release.

## Scope

- A USB HSM: can it take the existing key, how it is backed up, what replaces it if it breaks.
- Infisical: whether it imports an existing key, and its licence (both unknown).
- Sandboxing the tag's build, which today runs as the maintainer and can read the age identity file, the
  `release-keys` checkout and the `gh` login.

## Acceptance

- [ ] A recommendation, with the backup and recovery path of each option; a change of ADR-038 needs a new ADR.
