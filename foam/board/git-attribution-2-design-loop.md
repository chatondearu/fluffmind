---
title: "chore(web): run cda-design-loop on Settings → Account (commit identity)"
status: in-review
priority: P2
updated: 2026-12-26
---

Epic: [[epic-git-attribution]] · Card [[git-attribution-2-profile-identity]] (shipped in
[#390](https://github.com/chatondearu/fluffmind/pull/390), closes #365) · DESIGN.md. Size **S**
(≤ half a day). Left over from #390: "`cda-design-loop` was not run on the new page"; AGENTS.md
requires it before a UI card is done.

## Goal

Settings → Account is checked against the root `DESIGN.md` at 375 / 768 / 1440, so
[[git-attribution-2-profile-identity]] can close.

## Acceptance

- [x] `cda-design-loop` on `/settings/account` (solo and team instance, both themes) at 375 / 768 /
      1440: PASS or PASS_WITH_NITS; Blocker and High fixed (up to 3 passes); the primary button is
      below the fields under 768px.
- [ ] Screenshots attached to the PR; every remaining nit listed.
- [x] No hard-coded colour or size, no hard-coded string (EN and FR checked).
- [x] Then [[git-attribution-2-profile-identity]] is set to `done` (its acceptance boxes are
      ticked against #390's tests and e2e `e2e/parity/git-identity.spec.ts`).

2026-12-26: PASS_WITH_NITS. Screenshots are not attached to the PR (maintainer: that box stays
unticked, the card stays not done). Nits: no gap between the Name field and the Email label;
inputs 40px at 375 ([[ui-redesign-settings-touch-targets]]); at 375 the section strip does not
scroll to Account; in French at 768 the sidebar footer is truncated.
