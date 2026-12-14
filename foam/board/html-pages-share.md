---
title: "feat: read-only public link for one HTML file"
status: backlog
priority: P2
updated: 2026-12-14
blocked_by: [html-pages-view]
---

Epic: [[epic-html-pages]] · PRD [[../prd/PRD-051-html-pages-and-sharing|PRD-051]] § share ·
ADR [[../decisions/ADR-033-html-pages-sandbox|ADR-033]] § Public link. Size M. After the viewer
(H9a). H10 a+b.

## Goal

An owner publishes one HTML file with a revocable read-only link. The stranger has no cookie.
Anonymous write does not exist (H11a).

## Done when

Research § D `html-pages-share`, with H10 a+b (expiry is a choice, including "until revoked"):

- [ ] `need()` is `Public` for `/s/<token>` and `/s/<token>/raw` only. A deeper path does not
      fall through to the SPA. `gate` marks those two paths public on a solo lock as well as in
      team mode (the invitation paths are not the pattern).
- [ ] Token is `random_token` (32 bytes) stored as `token_key` (SHA-256). HTML files only.
      Read only. The owner creates them. A writer cannot. Revoking one link leaves any other
      link to the same file (research § B.1).
- [ ] The owner chooses expiry: default 7 days, at most 30 days, or "until revoked" (no expiry)
      as an explicit choice. "Until revoked" is not the default.
- [ ] Revoke list for the owner. Unknown, expired and revoked answer 404.
- [ ] Own rate limit. It does not increment the login counters.
- [ ] No `Set-Cookie`. `X-Robots-Tag: noindex`. `Cache-Control: private, no-store`.
      `Referrer-Policy: no-referrer`. The raw response uses ADR-033's CSP.
- [ ] Wrapper chrome outside the frame, so the page cannot cover the label.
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
- [ ] A browser test on the public page asserts `parent` access throws and the sandbox has no
      `allow-same-origin`.
- [ ] Remote: a relayed create is refused. The viewer's local CSP still applies when the owner
      views the remote file.
