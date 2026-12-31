---
title: "feat(android): attach, photograph, open and save files"
status: in-progress
priority: P2
updated: 2026-12-31
blocked_by: [android-1-product-project, android-3-export-import]
---

Epic: [[epic-android]] · Plan [[../plans/PLAN-055-android-app|PLAN-055]] · decisions O12, O13.

## Goal

The attachment features of the SPA work inside the WebView.

## Scope

- File chooser for "Attach file", `/image` and `/media` (accept types and multiple selection kept) with the system file
  and photo pickers, and "Take a photo" through the camera app, with no permission (O12).
- "Open in new tab" and a PDF's "Open" lead to "Open in…" and "Save to…" (O13): the app hands the file to another app
  through a content URI with a one-time read grant, never a loopback URL or the session cookie.
- Cancelling a chooser leaves the page usable.
- The same on a remote vault where its server allows attachment writes (checked in [[android-11-remote-servers]]).

## Acceptance

CI:

- [ ] Emulator: pick a file through the chooser, it appears in `attachments/` with its bytes; cancel then pick again
      works; "Save to…" writes the same bytes out.
- [ ] No component of the app is exported other than the launcher activity; the content provider grants per URI only.
- [ ] This slice adds no permission to the merged manifest (`CAMERA` included).

Phone:

- [ ] A gallery photo and a camera photo are attached and shown; a PDF opens in a viewer app; an upload over 25 MiB
      says why it is refused.
