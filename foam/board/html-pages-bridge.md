---
title: "feat: postMessage bridge with per-file grants for an HTML page"
status: backlog
priority: P2
updated: 2026-12-17
github_issue: 379
blocked_by: [html-pages-view]
---

Epic: [[epic-html-pages]] · PRD [[../prd/PRD-051-html-pages-and-sharing|PRD-051]] § bridge ·
ADR [[../decisions/ADR-033-html-pages-sandbox|ADR-033]] § Bridge · Plan
[[../plans/PLAN-051-html-pages|PLAN-051]] § 4. Size M. H2b. Not in the first slice. Key-value
storage (H6b) is [[html-pages-storage]], the next PR (split 2026-12-17: the L slice did not fit one
PR).

## Goal

A page can ask the parent for data the user granted to that file. The parent holds the cookie.
Public pages have no bridge.

## Open at intake

PRD-051 does not answer these; grill the maintainer before coding: whose grant it is (per user, or
for every reader of the vault), which read methods the bridge offers (note text only, or
attachments too), whether a grant follows a move of the page or of the granted file, and whether
grants work on a remote vault (device route + relay) or stay local-only. Today a
`/api/vaults/{vault}/pages/…` route falls to `Need::Vault(_, Owner)`, not a device route, not
relayed: the card adds an explicit `need` branch (PLAN-051 § 4).

## Acceptance

Research § D `html-pages-bridge`, H2b part:

- [ ] `postMessage` bridge. Per-file grants (what this page may read), not an account ACL
      (H12a stays: accounts use vault roles, strangers the public link).
- [ ] The parent holds the cookie, performs the read, and posts the result back. The page never
      receives the session.
- [ ] Messages are accepted only when `event.source` is that iframe's `contentWindow`. The
      origin is `"null"`, so it is not the check. Reuse the ADR-032 § 6 / comparison § 5 sketch.
      Do not invent a second protocol. Do not wire plugin WASM methods.
- [ ] No bridge on a public page (`/s/…`), including when the owner is also logged in.
- [ ] The grant UI states H4b's consequence: the page can send its own text, and granted data,
      to any `https:` host.
- [ ] Viewer CSP is unchanged (`connect-src https:` already). `allow-same-origin` stays absent.

## Tests to add

- [ ] Rows in `tests/solo_lock.rs` and `tests/team_mode.rs` for any new route, including the
      device-route rows.
- [ ] A browser test asserts `parent` access throws and the sandbox has no `allow-same-origin`.
- [ ] A message from another window is ignored. An ungranted read is refused.
- [ ] A public page has no bridge listener outcome: a message from `/s/…` does not read the vault.
- [ ] Desktop window still loads the frame (`desktop::route` unchanged). The remote viewer still
      gets the local CSP.
