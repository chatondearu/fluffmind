---
title: "test: CI fails only on regressions (three known flakes)"
status: in-review
priority: P1
updated: 2026-12-22
blocked_by: []
---

Orchestrator request, 2026-12-22. Test code first; a code change only when the root cause is in the
code (then the smallest fix, no feature work). Same spirit as [[graph-layout-timing-test-flake]].

## Goal

A red CI run means a regression, never a race in a test: each known flake gets its root cause found
and fixed with a deterministic wait or ordering.

## Problem

Three tests fail now and then with no change to what they cover. Each failure costs a
`gh run rerun --failed` and teaches people to ignore red CI.

1. **Rust, `crates/fluffmind-server/tests/agent_api.rs`, `a_team_token_follows_its_issuers_role`.**
   Failed on PRs #403, #405 and #407, green each time after `gh run rerun --failed`. Find the race,
   ordering or timing it depends on (e.g. a role change seen by the gate before or after the
   request, a shared state between tests, a clock) and fix it in the test, or in the code if the
   code really answers with a stale role.
2. **Frozen daemon, `crates/fluffmind-daemon/tests/mesh.rs`, `t5_peers_sync_*`** (today
   `t5_peers_sync_through_a_relay_with_direct_addresses_disabled`). The daemon is frozen
   (ADR-021): **test-only fix**, no change to its behavior, no feature work, iroh stays pinned.
3. **e2e, `e2e/parity/history.spec.ts`**, step "An owner deletes a version, then clears the
   history": `const before = await versions.count()` runs right after the palette's "Show history"
   opens the panel, before the version list has loaded, so `before` is `0` and
   `toHaveCount(before - 1)` fails with "expected -1, received 2". Wait for the list to load (e.g.
   expect the known version count, or a first row visible) before reading the count.

## Root causes (2026-12-22)

1. **`a_team_token_follows_its_issuers_role`: a server bug, not a stale role.** Reproduced: 7 of 180
   runs failed with `database is locked`, in `update_user` or `create_agent_token`. Their
   transactions were deferred: they read, then write, and SQLite refuses that upgrade at once (no
   busy timeout) while another connection writes. In the test that other write is the version
   store's: the default `snapshot_idle` is zero, so a save ends its session and the history thread
   stores the author's pseudonym in `fluffmind.db`. In production it is the CLI next to `serve`.
   Fix: `Store::open` makes transactions immediate, so they wait for the lock
   (`a_change_waits_for_another_connections_write`).
2. **`t5_peers_sync_…`: the failure itself was not reproduced** (300 unfixed runs passed, 180 of them
   60 at a time); the race is measured. The test enrolled before the peers had registered with the
   relay, which drops packets for an unknown peer. In 179 of those 180 runs enrolment took over a
   second (QUIC's first retransmit), once 3.2 s, while the peers had a home relay after about 0.3 s.
   A slow enough registration runs that backoff into the daemon's 15 s connect timeout. Fix: wait
   until the relay has accepted both peers. Test only.
3. **`history.spec.ts`:** reproduced, 6 of 20 (`-1` expected, `2` received). The panel empties its
   list on open and loads it after the editor's flush. Fix: wait for the first row, then count.

## Out of scope

- Any feature work; the frozen daemon's behavior.
- Dependabot.
- Other flakes: a new one found on the way gets its own card, linked here.

## Acceptance

- [x] Each of the three is fixed with a deterministic wait or ordering: **no retries, no sleeps,
      no raised timeouts** added to hide it. The root cause of each is written in this card (or the
      PR) in one or two sentences.
- [x] Each fixed test passes **20 runs in a row** locally (e.g. `cargo test -p fluffmind-server
      --test agent_api a_team_token_follows_its_issuers_role` in a loop; the daemon test likewise;
      `pnpm run test:parity -- history.spec.ts --repeat-each 20`), results reported in the PR.
      (Both Rust tests: 180 of 180 in parallel loops, not committed. The history spec: 20 of 20
      with `--workers=1`, as its repeats share one vault folder.)
- [ ] `mise exec -- cargo test` and `pnpm run test:parity` green; CI green.
- [x] The history spec change follows `AGENTS.md` § UI work (UI redesign parity): it still runs on
      the `app` target, no `status.json` item flips, no test disabled or skipped.
