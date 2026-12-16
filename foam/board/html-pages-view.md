---
title: "feat: open a vault HTML file in a sandboxed iframe"
status: ready
priority: P2
updated: 2026-12-17
github_issue: 376
---

Epic: [[epic-html-pages]] · PRD [[../prd/PRD-051-html-pages-and-sharing|PRD-051]] § viewer ·
ADR [[../decisions/ADR-033-html-pages-sandbox|ADR-033]] · Plan
[[../plans/PLAN-051-html-pages|PLAN-051]] § 1. Size M. First slice (H9a).

## Goal

A read role opens a vault `.html` or `.htm` file in an app-origin iframe whose sandbox matches
the response CSP, without `allow-same-origin`, and without a bridge or a share route.

## Acceptance

Research § D `html-pages-view`, updated for H4b, H5b and H8b:

- [ ] `.html` and `.htm` show in the tree as their own entries, not as notes and not as
      attachments (H3a). The attachment route does not serve them.
- [ ] A read role opens the file in an iframe
      `sandbox="allow-scripts allow-forms allow-downloads"` with no `allow-same-origin`, no
      popups, no top navigation, no modals, and `allow=""` (H1a, H5b).
- [ ] The response CSP is ADR-033's header: same sandbox including `allow-downloads`,
      `connect-src https:`, `img-src data: blob:`, `script-src 'unsafe-inline'`,
      `form-action 'none'`, and the rest of the § A.3 list. `nosniff`, `no-referrer`, CORP
      `same-origin`, `Content-Type: text/html; charset=utf-8`.
- [ ] A file over 25 MiB is 413 and is not rendered (H8b).
- [ ] No `postMessage` bridge and no public-link route (H2b and H9a are later cards).
- [ ] Always on: no module flag (H14a).
- [ ] Chrome label outside the iframe, design-system tokens, English and French (research § A.5).
- [ ] Desktop window loads the frame. `desktop::route` is unchanged.
- [ ] A remote vault is proxied and the local process sets this CSP (H13a).

## Tests to add

- [ ] Rows in `tests/solo_lock.rs` and `tests/team_mode.rs` for the new route, including the
      device-route rows (a device credential may read, `Need::Ui`).
- [ ] A test asserts `allow-same-origin` is absent from the iframe sandbox and from the CSP.
- [ ] A browser test (Chromium, and WebKitGTK if the window build is in CI) asserts access to
      `parent` throws, and that a `fetch` of the vault API from the page does not reach it with the
      session (H4b). On the `http://127.0.0.1` parity instances `connect-src https:` blocks that
      fetch: assert the block and that no request arrives (PLAN-051 § 1).
- [ ] Desktop window load of the frame (`desktop::route` unchanged).
- [ ] Remote proxy: the browser-facing response carries the local CSP, not the upstream one.
