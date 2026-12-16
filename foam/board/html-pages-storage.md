---
title: "feat: key-value storage with a quota for an HTML page"
status: backlog
priority: P2
updated: 2026-12-17
github_issue: 380
blocked_by: [html-pages-bridge]
---

Epic: [[epic-html-pages]] · PRD [[../prd/PRD-051-html-pages-and-sharing|PRD-051]] § bridge ·
ADR [[../decisions/ADR-033-html-pages-sandbox|ADR-033]] § Bridge · Plan
[[../plans/PLAN-051-html-pages|PLAN-051]] § 5. Size M. H6b, split from [[html-pages-bridge]]
(2026-12-17).

## Goal

A page stores a small key-value map through the bridge, with a quota in `fluffmind.db`. Not
browser `localStorage`, and not `allow-same-origin`.

## Open at intake

PRD-051 does not answer these; grill the maintainer before coding: the quota size, whether the
store is per user or shared per page, what happens to it when the page moves or is deleted, and
whether it works on a remote vault (device route + relay) or stays local-only (PLAN-051 § 5: the
route class is set by the card, not the `Owner` fallback).

## Acceptance

- [ ] Bridge methods for get, set, remove and list keys. The parent calls the server with the
      session; the page never receives it.
- [ ] Quota in `fluffmind.db`. A write past the quota is refused and the previous value remains.
- [ ] No storage on a public page (`/s/…`): it has no bridge.
- [ ] `allow-same-origin` stays absent; viewer CSP unchanged.

## Tests to add

- [ ] Rows in `tests/solo_lock.rs` and `tests/team_mode.rs` for any new route, including the
      device-route rows.
- [ ] Quota: a write past the quota is refused and the previous value remains.
- [ ] A browser round trip through the bridge; `parent` access still throws.
