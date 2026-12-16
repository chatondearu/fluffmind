---
title: "feat(server): per-author snapshot commits, generated messages, quiet idle windows"
status: backlog
priority: P1
updated: 2026-12-16
github_issue: 364
---

Epic: [[epic-git-attribution]] · PRD [[../prd/PRD-053-git-snapshot-attribution|PRD-053]] (A1, A2,
A5/Q2, Q2-bis a, Q1, Q3 a, Q4 a) · ADR [[../decisions/ADR-035-snapshot-attribution|ADR-035]] · Plan
[[../plans/PLAN-053-git-snapshot-attribution|PLAN-053]] § snap-1. Size L.

**Gate:** PRD-053 open questions G1–G4 (asked 2026-12-16); Ready once answered.

## Goal

A vault's snapshots commit one group per author, after that author's pause, with a generated
message and trailers, and never with an account email.

## Scope

- `server.rs`: `Actor { user, via }` on `VaultEvent`, passed by every emit helper from the
  caller (`Member`, `SoloSession`, `AgentAuth`, device session); `send_quiet` →
  `Snapshotter::touched(actor, change)`.
- `snapshot.rs`: attribution map (path → last author, other authors, via, kind, move source),
  per-author 5 min idle timer, 30 s pause after 1 h of continuous writes (durations overridable
  in tests), one commit per group (`git add -A -- <paths>`, `--author`, committer env, message on
  stdin), one push per run; unattributed dirty paths per PRD-053 G1.
- `snapshot/message.rs` (pure): subject, body, `Fluffmind-Vault:`, `Fluffmind-Via:`,
  `Co-authored-by:`.
- Migration: table `git_identity` (`NULL` user = solo owner); pseudonym + noreply email generated
  at first need (format / domain per PRD-053 G3, G4).
- `POST /api/sync/snapshot`: 10 s gap per vault → `429 { retryAfter }`; SSE `reason: "snapshot"`
  after every run; shutdown (`server::Handle` drain) commits every group.

## Acceptance

- [ ] Two users editing different notes → two commits, each `--author` = that user's identity,
      committer = the instance; one shared note → one commit by its last author with
      `Co-authored-by:` the other.
- [ ] An agent token write → author = the token's owner, `Fluffmind-Via: agent <token name>`; a
      device write → `Fluffmind-Via: device <label>`; a browser write → `web`.
- [ ] A move commits the move and its link rewrites together, `Move a → b` in the subject.
- [ ] No commit while an author keeps writing within 5 min; after 1 h of writes, a 30 s pause
      commits; Snapshot now and shutdown commit every group.
- [ ] `git log` never contains an account email; a pseudonym stays the same across restarts.
- [ ] A second `POST /api/sync/snapshot` within 10 s is a 429; `/api/events` sends `snapshot`.
- [ ] GitHub / `sync` vaults: push, writer marker, `diverged`, tree caps unchanged
      (`tests/github_vault.rs`, `tests/single_writer.rs` green).
- [ ] Root `AGENTS.md` snapshot paragraph updated; `cargo fmt --check`, `clippy -D warnings`,
      `cargo test`, `pnpm run parity` green.
