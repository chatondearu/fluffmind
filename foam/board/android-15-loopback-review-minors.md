---
title: "fix(security): review minors of the loopback cookie change and of export / import (PR 442, 443)"
status: backlog
priority: P3
updated: 2026-12-30
---

Epic: [[epic-android]] · follows [[android-12-loopback-cookie]].

## Goal

Prove or dismiss the two non-blocking findings of the review of PR 442, and fix what holds. Neither is proven.

## Findings

- A framed error answer of `/api/pages/{*path}` (404, 413, a relayed 502) carries no
  `Cross-Origin-Embedder-Policy`, so the frame may show the browser's block page instead of the error.
- On WebKit, `img-src https:` still allows `https://127.0.0.1:<port>` from a Mermaid label. It needs a loopback
  certificate the machine trusts.

## Also: minors of the review of PR 443 (export and import)

- Export downloads are not limited: one zip is built at a time, but any number of finished ones can be streaming,
  each holding its temp file in the data dir.
- An entry refused after its folders were made leaves them behind, empty.
- With content roots, a non-UTF-8 name outside them still blocks the export.

## Also: minors of the review of PR 445 (phone UI), noted 2026-12-31

- On the phone, Settings → Vault folder and remove help still name `fluffmind.toml`.
- The welcome banner shows the app-private folder path.
- Onboarding takes a free folder path ([[android-10-vaults]] scope).
- A remote vault keeping its Git status on Android is only unit-tested.

## Also: minors of the review of PR 448 (attachments), noted 2026-12-31

- A photo is silently lost if Android ends the app while the camera is open.
- Opened files and photos stay in the app's private cache until an app start more than 24 h later.
- The photo picker ignores the input's `accept`, and a HEIC photo is refused.

## Acceptance

- [ ] Each finding is reproduced in a browser and fixed with a test, or closed here with what shows it does not happen.
- [ ] The three export / import minors are fixed with a test, or closed here with why they stay.
- [ ] The three attachment minors are fixed, or closed here with why they stay.
