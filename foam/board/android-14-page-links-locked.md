---
title: "fix: a link from one HTML page to another does not load on a locked instance"
status: ready
priority: P3
updated: 2026-12-30
---

Found while reviewing PR 442 ([[android-12-loopback-cookie]]). It happens on `main` without that PR too.

## Problem

An HTML page is sandboxed without `allow-same-origin`, so its origin is opaque. A link in it to another page of the
vault is then a cross-site navigation: `fm_session` (`SameSite=Strict`) is not sent, and a locked instance answers
401. Chromium and Firefox both (CI, 2026-12-30); an instance without a lock loads the page.

A remote vault's page is the same case one step earlier: its link asks cross-site, and the relay refuses every
cross-site request with a 403 (ADR-025 § 5), lock or not. Also before android-12.

## Scope

- Make the link work on a locked instance, or say in the guide that it does not.
- The page sandbox, the page CSP and the cookie's `SameSite` are not loosened without the maintainer's choice.
- `e2e/parity/loopback.spec.ts` states today's behaviour (the `lock password` link cases): change them with the fix.

## Acceptance

- [ ] A test clicks a link between two pages on a locked instance and sees the second page, or the guide says it
      cannot.
