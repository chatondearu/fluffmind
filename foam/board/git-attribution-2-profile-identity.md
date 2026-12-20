---
title: "feat: commit identity in Settings → Account"
status: in-review
priority: P1
updated: 2026-12-20
github_issue: 365
blocked_by: [git-attribution-1-server]
---

Epic: [[epic-git-attribution]] · PRD [[../prd/PRD-053-git-snapshot-attribution|PRD-053]] (Q1,
Q1-bis a) · ADR [[../decisions/ADR-035-snapshot-attribution|ADR-035]] § 5 · Plan
[[../plans/PLAN-053-git-snapshot-attribution|PLAN-053]] § snap-2. Size M.

## Goal

Each user (the solo owner too) can set the name and email their snapshot commits carry; without
one they see what is in use (solo: the repository's identity if set, else the pseudonym; PRD-053
G2–G4).

## Scope

- `GET|PUT /api/account/git-identity` `{ name, email }` (`Need::Signed`; empty both = back to the
  pseudonym; email `local@domain`, name ≤ 100 characters, no control characters, no `<` `>`);
  `GET` adds `pseudonym { name, email }`. Device 403, not relayed to a remote server; rows in
  `tests/solo_lock.rs` and `tests/team_mode.rs`.
- SPA: Settings → Account (`pages/settings/account.vue`, every signed-in session), two fields,
  help on GitHub's `…@users.noreply.github.com` address, the pseudonym shown when empty. EN + FR,
  DESIGN.md tokens; below 768px the primary button after the fields.

## Acceptance

- [x] A set identity is the `--author` of the user's next commit; clearing it goes back to the
      same pseudonym.
- [x] Invalid email, a name with `<`, `>` or a newline → 400, nothing stored.
- [x] Team member A cannot read or set B's identity; a device credential gets 403.
- [ ] App-only e2e: set, reload, clear; `cda-design-loop` run; `pnpm lint|typecheck|test` and
      `cargo test` green.
- [x] User guide Git section mentions the field.
