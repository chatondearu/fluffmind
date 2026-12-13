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

## Acceptance

- [ ] An inline wikilink or Markdown link that resolves to a vault attachment (the SPA's
      `resolveAttachment`) is marked like a chip (`data-vault-file`) and handled by the same click
      handler: plain click → media page, Alt-click → right pane (in place under 768px, see
      [[split-narrow-open-in-place]]), Ctrl/Cmd-click (and middle click) → raw file in a new tab.
- [ ] A link to a note or an external URL is unchanged; an unresolved file link stays as today.
- [ ] Unit test for the marking (editor-blocks or `apps/web` link rendering): file link gets
      `data-vault-file`, note link and URL do not.
- [ ] Parity test on the `app` target (`e2e/parity/media.spec.ts`): click and Alt-click an inline
      `[[file.pdf]]`; i18n unchanged unless a new string appears (EN + FR then).
