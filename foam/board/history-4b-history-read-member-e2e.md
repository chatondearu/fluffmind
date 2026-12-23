---
title: "test(web): History e2e for a read member (no Restore, no owner actions)"
status: in-review
priority: P2
updated: 2026-12-23
blocked_by:
  - history-4-history-ui
---

Epic: [[epic-note-history]] · Deferred from [[history-4-history-ui]].

## Goal

A team-mode browser check that a `read` member opens History, previews and compares, and sees no
Restore, no "Delete this version…" and no "Clear history…"; a `write` member sees Restore only.

## Acceptance

- [x] A test in `e2e/parity/history.spec.ts` (team instance, app target guard per `AGENTS.md`).
