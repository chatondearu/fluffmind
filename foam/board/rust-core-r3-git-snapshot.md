---
title: "feat(core): optional per-vault Git snapshot, never a nested init"
status: in-progress
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r1-vault-file-api]
---

Slice R3 of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **M**). Epic: [[epic-rust-core]]. Carries audit S1 part 2 and the S0 follow-up rule on the Rust side.

## Goal

Each vault has `git = off | commit | sync`: a debounced snapshot with a "Snapshot now" action and a `diverged` status, replacing git-live for core-backed vaults.

## Acceptance

- [ ] Integration test on a temp repo: N saves → one commit after the debounce (default 2 min idle).
- [ ] Rejected push (bare remote advanced) → local commit kept, status `diverged`, no file overwritten.
- [ ] Folder inside another repo without `git_init = true` → no nested `.git`; a probe error counts as "inside" (tests).
- [ ] `git = off` → no `git` process is spawned (test with no `git` on `PATH`).
- [ ] Uses the host's `git` if present; with no `git` on `PATH`, a vault with a snapshot mode reports `unavailable` and saves still work (test). No Git is bundled (owner decision 7).
- [ ] `SyncStatusBar` shows the Rust status for core-backed vaults.
