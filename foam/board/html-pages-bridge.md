---
title: "feat: postMessage bridge and key-value storage for an HTML page"
status: backlog
priority: P2
updated: 2026-12-14
blocked_by: [html-pages-view]
---

Epic: [[epic-html-pages]] · PRD [[../prd/PRD-051-html-pages-and-sharing|PRD-051]] § bridge ·
ADR [[../decisions/ADR-033-html-pages-sandbox|ADR-033]] § Bridge. Size L. H2b and H6b together.
Not in the first slice.

## Goal

A page can ask the parent for data the user granted to that file, and store a small key-value
map through the same bridge. The parent holds the cookie. Public pages have no bridge.

## Done when

Research § D `html-pages-bridge`, plus H6b:

- [ ] `postMessage` bridge. Per-file grants (what this page may read), not an account ACL
      (H12a stays: accounts use vault roles, strangers the public link).
- [ ] The parent holds the cookie, performs the read, and posts the result back. The page never
      receives the session.
- [ ] Messages are accepted only when `event.source` is that iframe's `contentWindow`. The
      origin is `"null"`, so it is not the check. Reuse the ADR-032 § 6 / comparison § 5 sketch.
      Do not invent a second protocol. Do not wire plugin WASM methods.
- [ ] No bridge on a public page (`/s/…`), including when the owner is also logged in.
- [ ] H6b: key-value storage via the bridge, quota in `fluffmind.db`. Not browser `localStorage`,
      and not `allow-same-origin`.
- [ ] The grant UI states H4b's consequence: the page can send its own text, and granted data,
      to any `https:` host.
- [ ] Viewer CSP is unchanged (`connect-src https:` already). `allow-same-origin` stays absent.

## Tests to add

- [ ] Rows in `tests/solo_lock.rs` and `tests/team_mode.rs` for any new route, including the
      device-route rows.
- [ ] A browser test asserts `parent` access throws and the sandbox has no `allow-same-origin`.
- [ ] A public page has no bridge listener outcome: a message from `/s/…` does not read the vault.
- [ ] Quota: a write past the quota is refused and the previous value remains.
- [ ] Desktop window still loads the frame (`desktop::route` unchanged). The remote viewer still
      gets the local CSP.
