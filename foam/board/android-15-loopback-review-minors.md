---
title: "fix(security): unproven review minors of the loopback cookie change (PR 442)"
status: backlog
priority: P3
updated: 2026-12-30
---

Epic: [[epic-android]] · follows [[android-12-loopback-cookie]].

## Goal

Prove or dismiss the two non-blocking findings of the review of PR 442, and fix what holds. Neither is proven.

## Findings

- A framed error answer of `/api/pages/{*path}` (404, 413, a relayed 502) carries no
  `Cross-Origin-Embedder-Policy`, so the frame may show the browser's block page instead of the error.
- On WebKit, `img-src https:` still allows `https://127.0.0.1:<port>` from a Mermaid label. It needs a loopback
  certificate the machine trusts.

## Acceptance

- [ ] Each finding is reproduced in a browser and fixed with a test, or closed here with what shows it does not happen.
