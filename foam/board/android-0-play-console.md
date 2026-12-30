---
title: "chore(android): Play Console organisation account and app entry (maintainer)"
status: backlog
priority: P2
updated: 2026-12-30
---

Epic: [[epic-android]] · PRD [[../prd/PRD-055-android-app|PRD-055]] · decision O17. **Maintainer only**: accounts,
identity documents and keys never go through an agent or a chat.

## Goal

A Play Console organisation account that can publish `io.github.chatondearu.fluffmind`.

## Acceptance

CI: nothing.

Phone: nothing.

Maintainer:

- [ ] Organisation account created and verified (re-check what Google asks for an organisation, e.g. a D-U-N-S number).
- [ ] Package name registered / Android developer verification done (Console checklist), with the app signing
      certificate, so the APK outside Play installs (re-check what that asks).
- [ ] App entry created with the package name. Play App Signing: Google does **not** generate the key; the
      maintainer's is enrolled with PEPK ([[android-2-signing-bundle]], ADR-038).
- [ ] The Console's own checklist read, and any requirement missing from PRD-055 added to it.
