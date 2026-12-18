---
title: "test: HTML pages in the desktop window (WebKitGTK, WebView2) and its downloads"
status: backlog
priority: P2
updated: 2026-12-18
blocked_by: [html-pages-view]
---

Epic: [[epic-html-pages]] · ADR [[../decisions/ADR-033-html-pages-sandbox|ADR-033]] ·
[[../decisions/ADR-027-native-desktop-window|ADR-027]]. Left over from PR #384: the frame was
only checked in Chromium, and no test opens a real window.

## Goal

A person checks a `/p/` page in the desktop window, and the download behaviour is decided.

## Acceptance

- [ ] Real window on Linux (WebKitGTK 4.1), macOS and Windows (WebView2): the frame loads, the
      page's script runs, `parent` access throws.
- [ ] Downloads a page starts (`allow-downloads`), by reading `window.rs` today, not run:
      a `blob:` or `data:` download is dropped without a word; an `http(s)` download goes to the
      system browser with no click, so a page script can send data past the page's
      `connect-src https:` limit. Maintainer decided 2026-12-18: keep this behaviour (pages are
      expected to come from the owner or their team).
- [ ] A test or a written manual check confirms that behaviour.
