---
title: "feat(editor): upload by paste, drop and button; render vault images and ![[…]] embeds"
status: done
priority: P1
updated: 2026-12-13
blocked_by: [attachments-1b-upload]
---

Shipped: PR #224 (merged 2026-12-09). Board status reconciled on 2026-12-13.

Epic: [[epic-attachments]] · PRD [[../../prd/PRD-046-attachments|PRD-046]] § 6 (editor, resolution) ·
ADR [[../decisions/ADR-026-vault-attachments|ADR-026]] § 2, 5. PDFs, attachment links and the
picker are [[attachments-3-pdf-links-picker]]; until then an uploaded PDF inserts its line and shows
the broken-embed placeholder's "Open" link.

## Goal

A writer pastes, drops or picks a file and sees the image in the page; existing `![alt](path)` and
Obsidian `![[photo.png]]` lines render from the vault.

## Scope

- `DESIGN.md` first: `upload-placeholder` (caption line with progress text), `broken-embed`
  (`slate`, dashed `hairline`, the raw target, "Open" when a file exists but cannot show), the
  "Attach file" `icon-button` (paperclip, `aria-label` + tooltip) in the `top-bar` right group, and
  its item in the mobile bottom bar's `⋯` menu (`DESIGN.md` § Responsive: primary controls at the
  bottom).
- Resolution helper (pure TS, unit-tested, in `apps/web` or `editor-blocks` next to
  `resolveWikilink`): PRD-046 § 6 "Resolution", plus `relativeLink(noteId, attachmentPath)` that
  writes `../`-relative paths.
- Attachment list: `GET /api/attachments?vault=` cached per vault, refreshed on a vault event
  `change: "attachment"` and after an own upload.
- Upload: `POST /api/attachments?vault=&name=` with the raw `File` body and
  `Content-Type: application/octet-stream`; client-side pre-check of type and 25 MiB (the server
  stays the authority). A pasted file named `image.png` (browser default) becomes
  `pasted-YYYYMMDD-HHMMSS.<ext>`.
- Entry points: paste (`clipboardData.files`; plain text paste unchanged, `LineBlock.vue`), drop of
  files on the editor (`dataTransfer.types` includes `Files`; block reordering unchanged,
  `BlockEditor.vue`), the "Attach file" button, slash command "Image or file"
  (`slash-commands.ts`). All open the same flow; the button and slash command use a hidden
  `<input type="file" accept="…" multiple>`. Hidden for a `read` role.
- Insertion: a placeholder line per file after the current block, then `![](<relative path>)` (empty
  alt: the image block's existing alt prompt asks for one); on error the placeholder goes and an
  error `toast` names the reason (413 too large, 415 type, 403 permission, 507 vault size limit,
  network).
- Rendering: `mdast-to-blocks.ts` also maps a paragraph that is only `![[target]]` or
  `![[target|alt]]` to the image block, keeping the source text exactly for `blocks-to-markdown.ts`
  (round-trip test). `ImageBlock.vue` resolves a non-URL `src` to
  `/api/attachments/<path>?vault=<v>` (segments encoded); unresolved → `broken-embed`.
- `img src` check: extend `sanitizeLinkUrl` (`inline-dom.ts`) with an image mode (`http:`,
  `https:` and relative paths only) instead of a second sanitizer, and use it in `ImageBlock.vue`
  (fixes today's unchecked binding); link mode keeps `mailto:` and `tel:`. SVG only through `<img>`.
- Delete (owner, PRD-046 Q5, 2026-12-09): the image block's menu gets "Delete file" for a `write`
  role, behind a confirm dialog that says the file leaves the vault (and stays in Git history on a
  GitHub vault); it calls `DELETE attachmentApi(vault, path)` with `body: {}` (A1b), refreshes the
  attachment list, and leaves the note's line in place (it then shows `broken-embed`). Hidden for
  a `read` role.
- A remote server's vault (`server` set in `VaultInfo`, id `<server>~<vault>`): upload and "Delete
  file" are hidden, like for a `read` role. The local binary relays attachments read-only (RS3: list
  and serve; `POST` and `DELETE` answer 405) and RS6 (2026-12-09) chose to record that gap
  (`apps/docs/guide/remote-servers.md`) rather than relay the streamed 25 MiB upload; relaying them
  is a card of its own when a need shows.
- URLs: `attachmentApi(vault, path)` (`composables/useVaultRoute.ts`, A1b) for `src`, upload
  (`vaultApi(vault, 'attachments?name=…')`) and delete.
- i18n EN/FR for every new string (`editor-i18n.ts`, `apps/web` locales).

PR: [#224](https://github.com/chatondearu/fluffmind/pull/224).

## Acceptance

- [x] Paste a screenshot, drop two files, and use the button: three images in order, files in
      `attachments/`, note lines relative (`../attachments/…` from a note in a folder).
- [x] A hand-written `![[photo.png]]` (file in any folder, unique name) and `![x](assets/y.png)`
      render; an ambiguous name and a missing file show `broken-embed`.
- [x] Round-trip: opening and saving a note with `![[a.png|alt]]` and `![](../attachments/b.png)`
      changes no byte.
- [x] `read` member: no button, no slash command, paste/drop of files does nothing (text paste works).
      (By the read-only editor and the host's missing `upload`; the browser test is A4's.)
- [x] A remote server's vault: no upload entry point and no "Delete file" (images still render).
      (`isRemoteVault` in `NoteEditor.vue`; the relay is [[remote-servers-attachment-writes]].)
- [x] A writer deletes an image's file from its block menu after confirming; the line stays and shows
      `broken-embed`; a `read` member has no "Delete file".
- [x] `pnpm lint`, `pnpm typecheck`, `pnpm test` green; `cda-design-loop` run (375/768/1440).

## Guard tests

- Resolution unit tests: relative with `..`, `..` above the root → unresolved, vault-root fallback,
  basename fallback unique / ambiguous / case, percent-encoded spaces, `|alt` suffix, `#heading`
  suffix ignored.
- `sanitizeLinkUrl` unit tests, image mode: `javascript:alert(1)`, `JaVaScRiPt:`,
  `data:image/svg+xml,…`, `file:///`, `mailto:`, `//evil.example/x.png` (protocol-relative) → not
  bound to `src`; link mode: existing cases unchanged, `mailto:` and `tel:` still allowed.
- An SVG attachment renders through `<img>` only (component test: no `v-html`, no `<object>`).
- Paste of plain text and drag of a block keep their current behaviour (existing tests stay green,
  one new test each for the file path).
