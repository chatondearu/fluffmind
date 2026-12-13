---
title: "feat(web): inline [[file]] links act like file chips"
status: in-progress
priority: P2
updated: 2026-12-13
blocked_by: []
---

Epic: [[epic-media]] § Deferred work · follow-up of [[media-6-split-pane-files]] (review of PR #311,
owner decision 2026-12-13). Size S.

## Goal

An inline link to a vault file (`[[file.pdf]]`, `[x](file.pdf)`, not an embed chip) behaves like a
file chip: plain click opens the media page, Alt-click the right pane, Ctrl/Cmd-click the raw file in
a new tab.

## Today

Embeds (`ImageBlock.vue`, `AttachmentChip.vue`, `PdfEmbed.vue`) carry `data-vault-file`, which
`NotePane.vue`'s click handler reads. Inline links to a file carry none, so Alt-click stays the
browser default (a download in Chrome) and a plain click leaves the app for the raw file.

## Decisions (owner, 2026-12-13)

- Treat inline file links like chips: click → media page, Alt-click → right pane, Ctrl/Cmd-click →
  raw file in a new tab.
- (During implementation: chips, embedded images and a PDF's "Open" opened the raw file on a plain
  click, so "like a chip" was ambiguous.) **Option 2:** a plain click on **any** vault file in a
  note (chip, embedded image, PDF "Open", inline `[[file]]` / `[x](file)` link) opens the media
  page `/v/<vault>/f/<path>`; Alt-click the right pane; Ctrl/Cmd- and middle-click the raw file in
  a new tab. One handler: `NotePane`'s `[data-vault-file]` click. A vault image is no longer
  focused by a click (arrow keys and its "Edit" menu item still reach its fields); a web image is.

## Acceptance

- [x] An inline wikilink or Markdown link that resolves to a vault attachment (the SPA's
      `resolveAttachment`) is marked like a chip (`data-vault-file`) and handled by the same click
      handler: plain click → media page, Alt-click → right pane (in place under 768px, see
      [[split-narrow-open-in-place]]: that card's job), Ctrl/Cmd-click (and middle click) → raw file
      in a new tab.
- [x] A link to a note or an external URL is unchanged; an unresolved file link stays as today.
- [x] Unit test for the marking (`packages/editor-blocks/src/inline-dom.test.ts`): file link gets
      `data-vault-file`, note link and URL do not.
- [x] Parity test on the `app` target (`e2e/parity/tree-move.spec.ts`, next to the media-6 test;
      `media.spec.ts` does not exist): click, Alt-click and Ctrl-click an inline `[[file.pdf]]` /
      Markdown link, a plain click on a chip and an embedded image; the chip / image tests of
      `attachments.spec.ts` updated. i18n unchanged (no new string).
