---
title: "epic: git snapshot attribution and quiet commits"
status: in-review
priority: P1
updated: 2026-12-20
github_issue: 363
---

PRD: [[../prd/PRD-053-git-snapshot-attribution|PRD-053]] · Plan:
[[../plans/PLAN-053-git-snapshot-attribution|PLAN-053]] · ADR:
[[../decisions/ADR-035-snapshot-attribution|ADR-035]] (proposed; amends ADR-021 § 4)

## Goal

Every snapshot commit names one author and how the change came in, says what changed, and never
lands while that author is still writing; the app shows unsynced changes and syncs on click
(maintainer decisions A1, A2, A5, A6, Q1–Q4, G1–G4, 2026-12-16; R1–R2, 2026-12-17: remote commits
never bring a conflict into the vault; no open question).

## Slices, in order

Sizes: S ≤ 1 day, M 2–5 days, L 1–2 weeks.

| # | Card | Size | Blocked by | Side |
| - | ---- | ---- | ---------- | ---- |
| snap-1 | [[git-attribution-1-server]] (#364) | L | — | server (actor, groups, messages, idle, identities, SSE) |
| snap-2 | [[git-attribution-2-profile-identity]] (#365) | M | snap-1 | server route + SPA Settings → Account |
| snap-3 | [[git-attribution-3-status-sync-now]] (#366) | S | snap-1 | SPA status row + parity test, 10 s gap on Snapshot now |

snap-2 and snap-3 can run in parallel once snap-1 ships.

## Deferred work

- [[git-identity-github-oauth]]: verified GitHub identity through OAuth (Q1-bis b), backlog.
- Version history, restore, trash (topic B): not planned here.

## Acceptance

- [ ] snap-1…3 done; ADR-035 accepted; PRD-053 shipped; root `AGENTS.md` snapshot paragraph and
      the Git section of the user guide describe per-author commits.
