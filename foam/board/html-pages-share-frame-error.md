---
title: "fix(web): show the 404 / 429 message inside a public link's frame"
status: backlog
priority: P2
updated: 2026-12-24
blocked_by: [html-pages-share]
---

Epic: [[epic-html-pages]] · from [[html-pages-share]] (review of #418).

## Goal

A visitor of a public link sees the "not available" or "too many requests" message, not a blank
frame, when `/s/v/<view id>` answers 404 or 429 inside the wrapper (those answers carry
`X-Frame-Options: DENY` and `frame-ancestors 'none'`).

## Acceptance

- [ ] A 404 and a 429 of `/s/v/<view id>` are readable inside the `/s/<token>` frame.
- [ ] The wrapper page itself still refuses to be framed, and a served page keeps ADR-033's headers.
