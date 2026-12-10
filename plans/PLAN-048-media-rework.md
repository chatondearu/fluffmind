# PLAN-048 — Media rework

- **Status**: draft
- **PRD**: [[../prd/PRD-048-media-rework|PRD-048]]
- **ADR**: [[../foam/decisions/ADR-029-attachments-next-to-notes|ADR-029]]
- **GitHub**: none (board: [[../foam/board/epic-media|epic-media]])
- **Date**: 2026-12-10

## Summary

New uploads go to `<note's folder>/attachments/`; attachment files show in the tree and move with
their links rewritten; an image drops in with no form, any other file as a chip; embed and link
modes convert by toggling `!`; a file dropped outside the editor does nothing.

## Constraints (from ADRs)

| ADR | Constraint |
| --- | ---------- |
| [[../foam/decisions/ADR-026-vault-attachments|ADR-026]] § 2–9 | Note-relative links, upload as `application/octet-stream` only, sniffed types, served headers, 25 MiB, tree cap: unchanged. |
| [[../foam/decisions/ADR-028-link-rewrite-on-move|ADR-028]] | A file move goes through `vault.rs::Job` (plan, journal, swaps, one snapshot) and the oracle; never a bare rename. |
| [[../foam/decisions/ADR-029-attachments-next-to-notes|ADR-029]] | `folder=` on upload; `PATCH /api/attachments/{*path}`; tree from `GET /api/attachments`; special folders hidden in the browser; `!` decides embed vs link. |
| [[../foam/decisions/ADR-012-workspace-content-roots|ADR-012]] | Uploads and moves stay inside the content roots. |
| [[../foam/decisions/ADR-025-remote-servers-local-proxy|ADR-025]] | Attachment writes are not relayed (405); the SPA hides them on remote vaults. |

## Scope

### In scope

PRD-048 § 6, in five cards.

### Out of scope

PRD-048 § 4.

## Technical approach

- **Drop guard and quiet image (MR0, SPA only)** — a window-level file drop guard in the layout
  (`layouts/default.vue` or a plugin) that leaves handled events alone; `ImageBlock.vue` gets a
  focusable root (`tabindex="0"`, accessible name, the block's keyboard surface) and shows its form
  only while focused; "Edit" in the block menu focuses the alt field.
- **Server (MR1)** — `attachments.rs`: parse `folder`, resolve `<folder>/attachments` through the
  existing guards (`join_relative`, dot segments, `contained`, `writable`, symlink check of each
  component, the same `create_dir` as today); keep the old target when absent. `api.rs` /
  `vault.rs`: `PATCH /api/attachments/{*path}` builds a `Job` whose moved item is one indexed
  attachment (relink already resolves attachment targets for folder moves: add the single-file
  case); `server.rs::need` row, `proxied_route` 405, `move_item` reuse for pins (none) and events.
- **Tree (MR2)** — `utils/vault-tree.ts`: build from notes + `useAttachments` paths (file nodes
  with `size`), folders from both; a `special(path, templatesFolder)` predicate and the view
  setting filter. `utils/tree-menu.ts` `rowMenu('file', rights)`; `RowMenuItems.vue` items;
  `useTreeDrag` drags files (target rule `moveTarget` unchanged); `useShell().relocate` calls the
  file route for a file; Settings → Vault toggle (`pages/settings/vault.vue`), state in a small
  composable next to `useNoteView`'s localStorage pattern.
- **Editor (MR3)** — upload host gets the note's folder; insertion writes link lines for
  non-images; `mdast-to-blocks.ts` maps a paragraph that is only a file link to a `file` block
  (source kept) rendered by an `AttachmentChip` (the `attachment-card` look, compact).
- **Modes and slash (MR4)** — a pure `toggleEmbed(line)` in `editor-blocks` (`!` on/off for
  `[..](..)`, `[[..]]`); block context menu (Reka `ContextMenu`, as the tree) and `⋯` with Edit,
  Show as embed / link, Open, Delete file; `slash-commands.ts`: `image` (upload images), `media`
  (was `file`), `embed`; palette mode `file` (`utils/palette.ts`) over the attachment list.

## Tasks

- [ ] [[../foam/board/media-0-drop-guard-quiet-image|MR0]] global drop guard, quiet image block (keyboard-focusable).
- [ ] [[../foam/board/media-1-server-folder-uploads-file-moves|MR1]] server: folder uploads, file moves with relink.
- [ ] [[../foam/board/media-2-tree-files|MR2]] tree: file rows, file row menu and drag, "Show special folders".
- [ ] [[../foam/board/media-3-drop-and-chips|MR3]] editor: note-folder uploads, chips.
- [ ] [[../foam/board/media-4-embed-link-modes|MR4]] editor: convert embed / link, `/embed`, `/image`, `/media`; PRD metrics; docs.

## Risks & mitigations

| Risk | Mitigation |
| ---- | ---------- |
| Relink of a single file misses a link form | Reuse ADR-028's fixture tables (`attachment-resolution`); add single-file cases to `tests/move_links.rs`. |
| A tree with thousands of files gets slow | Files come from the existing ≤ 20 000 list; folders stay collapsed; "Show special folders" off removes most rows. |
| The window drop guard breaks the editor or tree drop | Guard acts only on events no handler took (`!defaultPrevented`), never stops propagation; e2e for editor drop, tree drag and board drag. |
| Chip parsing changes a note's bytes | Round-trip tests on `lossless-corpus` plus chip lines. |
| Old SPA against new binary (or the reverse) | `folder` optional; a missing route is a 404 the SPA shows as a refusal. |

## Test plan

- [ ] `cargo test`: `tests/attachment_upload.rs` (folder target, guards), `tests/move_links.rs`
      (single-file move, links rewritten, `extension`), route rows in `solo_lock.rs` / `team_mode.rs`,
      `remote_proxy.rs` (405).
- [ ] Vitest: tree build with files and the special filter, `rowMenu('file')`, `toggleEmbed`,
      chip mapping round-trip, slash filtering.
- [ ] Playwright (app-only `e2e/parity/attachments.spec.ts`, `tree-move.spec.ts`): drop image + PDF,
      no form, chip, convert, file move from the tree, drop on the sidebar keeps the URL.

## Verification

- [ ] `pnpm lint`, `pnpm typecheck`, `pnpm test`; `cargo fmt --check`, `clippy -D warnings`,
      `cargo test`; `pnpm run parity` (no parser change expected)
- [ ] `cda-design-loop` 375 / 768 / 1440 on each SPA card
- [ ] Root `AGENTS.md` attachments paragraph, `apps/web/AGENTS.md` § Note page and § App shell,
      `apps/docs/guide/attachments.md`, `CHANGELOG.md`; PRD-048 § 10 measured, status `shipped`
