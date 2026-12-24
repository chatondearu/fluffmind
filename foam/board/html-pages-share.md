---
title: "feat: read-only public link for one HTML file"
status: in-review
priority: P2
updated: 2026-12-24
github_issue: 378
blocked_by: [html-pages-view]
---

Epic: [[epic-html-pages]] · PRD [[../prd/PRD-051-html-pages-and-sharing|PRD-051]] § share ·
ADR [[../decisions/ADR-033-html-pages-sandbox|ADR-033]] § Public link · Plan
[[../plans/PLAN-051-html-pages|PLAN-051]] § 3. Size M. After the viewer (H9a). H10 a+b and H15b
(2026-12-15).

Decided 2026-12-23 (maintainer): per client address (as the login limiter computes it, trusted
proxies included), 30 views and 10 failed lookups per minute, then 429 with `Retry-After`; neither
touches the login counters. "Rate limit" below means these values.

Decided 2026-12-23 (maintainer):

- Q1: a team link answers 404 while its creator is not an active owner of the vault.
- Q2: moving, renaming or deleting the page, or a folder that holds it, in the app revokes its
  links. Git, sync and disk changes leave the link on its path.
- Q3: over the failed-lookup limit the client is blocked entirely, valid links included.

## Goal

An owner publishes one HTML file with a revocable read-only link. The stranger has no cookie.
The page never runs at a URL that holds the long-lived token (H15b). Anonymous write does not
exist (H11a).

## Acceptance

Research § D `html-pages-share`, with H10 a+b (expiry is a choice, including "until revoked")
and H15b:

- [x] `need()` is `Public` for `/s/<token>` and `/s/v/<view id>` only. A deeper path does not
      fall through to the SPA. `gate` marks those two paths public on a solo lock as well as in
      team mode (the invitation paths are not the pattern).
- [x] The page never runs at a URL that holds the long-lived token (H15b). `/s/<token>` is a
      wrapper and contains no script of the page. It mints a single-use view id, valid 5
      minutes: random, stored hashed, bound to that link, consumed on the first GET, and dropped
      when the link is revoked or expires. The wrapper frames `/s/v/<view id>`.
- [x] The page's script can read only that spent id via `location`. H4b stays (`connect-src
      https:`), so a fetch to any `https:` host cannot leak a working link. Reload is a new view
      from the wrapper. A direct GET of a spent or expired view id is 404.
- [x] Token is `random_token` (32 bytes) stored as `token_key` (SHA-256). HTML files only.
      Read only. The owner creates them. A writer cannot. Revoking one link leaves any other
      link to the same file (research § B.1).
- [x] The owner chooses expiry: default 7 days, at most 30 days, or "until revoked" (no expiry)
      as an explicit choice. "Until revoked" is not the default.
- [x] Revoke list for the owner. Unknown, expired and revoked tokens answer 404. Revoking or
      expiring a link also drops view ids that have not been consumed yet.
- [x] Rate limit on minting, and a separate one on failed lookups. Neither increments the login
      counters.
- [x] No `Set-Cookie`. The response stays the public page when the browser also sends `fm_session`.
      `X-Robots-Tag: noindex`. `Cache-Control: private, no-store`.
      `Referrer-Policy: no-referrer` on the wrapper and on the frame, so the token is not sent
      as `Referer`. The frame response keeps ADR-033's full sandbox CSP.
- [x] Wrapper chrome outside the frame, so the page cannot cover the label.
- [x] The publish UI states the residual: the page can send its own text to any `https:` host
      (H4b), and the framed page does not hold a working link (H15b). `location` is only the
      spent view id.
- [x] Device credential cannot create a link (`device_route` unchanged for this). Open instance
      (`FLUFFMIND_ALLOW_OPEN=1`): 404.
- [x] Creating a link is not relayed to a remote vault (H13a). The stranger opens the storing
      server. The app opens a public URL in the system browser, not as the WebView's top frame.
- [x] The link does not follow a Git or sync copy of the file (it lives in `fluffmind.db`).
- [x] No anonymous write (H11a). No bridge on `/s/…`.

## Tests to add

- [x] Rows in `tests/solo_lock.rs` and `tests/team_mode.rs` for the public GET and for the
      owner-only create/revoke routes, including device-route rows (device credential: 403 on
      create; the public GET is not a device route).
- [x] Solo lock: the public GET is not 401. Expired, revoked and unknown tokens are 404.
- [x] A spent view id is 404. An expired view id is 404. Revoking the link makes a pending view
      id 404.
- [x] A browser test on the frame reads `location` and `document.referrer`: neither contains the
      long-lived token. `parent` access throws. The sandbox has no `allow-same-origin`.
- [x] Remote: a relayed create is refused. The viewer's local CSP still applies when the owner
      views the remote file.
