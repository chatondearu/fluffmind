---
title: "feat: read-only public link for one HTML file"
status: backlog
priority: P2
updated: 2026-12-17
github_issue: 378
blocked_by: [html-pages-view]
---

Epic: [[epic-html-pages]] · PRD [[../prd/PRD-051-html-pages-and-sharing|PRD-051]] § share ·
ADR [[../decisions/ADR-033-html-pages-sandbox|ADR-033]] § Public link · Plan
[[../plans/PLAN-051-html-pages|PLAN-051]] § 3. Size M. After the viewer (H9a). H10 a+b and H15b
(2026-12-15). Open at intake: the mint and failed-lookup rate limit values (not in PRD-051).

## Goal

An owner publishes one HTML file with a revocable read-only link. The stranger has no cookie.
The page never runs at a URL that holds the long-lived token (H15b). Anonymous write does not
exist (H11a).

## Acceptance

Research § D `html-pages-share`, with H10 a+b (expiry is a choice, including "until revoked")
and H15b:

- [ ] `need()` is `Public` for `/s/<token>` and `/s/v/<view id>` only. A deeper path does not
      fall through to the SPA. `gate` marks those two paths public on a solo lock as well as in
      team mode (the invitation paths are not the pattern).
- [ ] The page never runs at a URL that holds the long-lived token (H15b). `/s/<token>` is a
      wrapper and contains no script of the page. It mints a single-use view id, valid 5
      minutes: random, stored hashed, bound to that link, consumed on the first GET, and dropped
      when the link is revoked or expires. The wrapper frames `/s/v/<view id>`.
- [ ] The page's script can read only that spent id via `location`. H4b stays (`connect-src
      https:`), so a fetch to any `https:` host cannot leak a working link. Reload is a new view
      from the wrapper. A direct GET of a spent or expired view id is 404.
- [ ] Token is `random_token` (32 bytes) stored as `token_key` (SHA-256). HTML files only.
      Read only. The owner creates them. A writer cannot. Revoking one link leaves any other
      link to the same file (research § B.1).
- [ ] The owner chooses expiry: default 7 days, at most 30 days, or "until revoked" (no expiry)
      as an explicit choice. "Until revoked" is not the default.
- [ ] Revoke list for the owner. Unknown, expired and revoked tokens answer 404. Revoking or
      expiring a link also drops view ids that have not been consumed yet.
- [ ] Rate limit on minting, and a separate one on failed lookups. Neither increments the login
      counters.
- [ ] No `Set-Cookie`. The response stays the public page when the browser also sends `fm_session`.
      `X-Robots-Tag: noindex`. `Cache-Control: private, no-store`.
      `Referrer-Policy: no-referrer` on the wrapper and on the frame, so the token is not sent
      as `Referer`. The frame response keeps ADR-033's full sandbox CSP.
- [ ] Wrapper chrome outside the frame, so the page cannot cover the label.
- [ ] The publish UI states the residual: the page can send its own text to any `https:` host
      (H4b), and the framed page does not hold a working link (H15b). `location` is only the
      spent view id.
- [ ] Device credential cannot create a link (`device_route` unchanged for this). Open instance
      (`FLUFFMIND_ALLOW_OPEN=1`): 404.
- [ ] Creating a link is not relayed to a remote vault (H13a). The stranger opens the storing
      server. The app opens a public URL in the system browser, not as the WebView's top frame.
- [ ] The link does not follow a Git or sync copy of the file (it lives in `fluffmind.db`).
- [ ] No anonymous write (H11a). No bridge on `/s/…`.

## Tests to add

- [ ] Rows in `tests/solo_lock.rs` and `tests/team_mode.rs` for the public GET and for the
      owner-only create/revoke routes, including device-route rows (device credential: 403 on
      create; the public GET is not a device route).
- [ ] Solo lock: the public GET is not 401. Expired, revoked and unknown tokens are 404.
- [ ] A spent view id is 404. An expired view id is 404. Revoking the link makes a pending view
      id 404.
- [ ] A browser test on the frame reads `location` and `document.referrer`: neither contains the
      long-lived token. `parent` access throws. The sandbox has no `allow-same-origin`.
- [ ] Remote: a relayed create is refused. The viewer's local CSP still applies when the owner
      views the remote file.
