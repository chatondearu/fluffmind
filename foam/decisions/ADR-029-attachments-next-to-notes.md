# ADR-029 — Attachments next to their notes (`<folder>/attachments/`), shown and movable in the tree, embed or link

- **Status**: accepted (owner requests, 2026-12-10: [[../../prd/PRD-048-media-rework|PRD-048]] § 2; the points marked *technical choice* are the planner's, open to review)
- **Date**: 2026-12-10
- **Tags**: #architecture #storage #editor #ui
- **PRD**: [[../../prd/PRD-048-media-rework|PRD-048]] · Plan: [[../../plans/PLAN-048-media-rework|PLAN-048]] · Board: [[../board/epic-media|epic-media]]
- **Supersedes**: [[ADR-026-vault-attachments|ADR-026]] § 1 (storage: one `attachments/` folder at the vault root; "never … renamed or moved by the app") for **new** uploads and for moves. ADR-026 § 2–9 (note-relative links, routes, the one non-JSON write, serving safely, upload path, Git, remote servers, agents) stay in force.
- **Amends**: [[ADR-028-link-rewrite-on-move|ADR-028]] (an attachment can be the moved item on its own, through the same job), [[../../prd/PRD-047-tree-move|PRD-047]] § 4 (non-goal "showing attachments as tree rows; moving one attachment alone" lifted)
- **Unaffected**: [[ADR-001-markdown-git-source-of-truth|ADR-001]], [[ADR-012-workspace-content-roots|ADR-012]] (the app still writes only inside the content roots), [[ADR-025-remote-servers-local-proxy|ADR-025]] (attachment writes stay unrelayed: card `remote-servers-attachment-writes`)

## Context

ADR-026 put every upload in one `attachments/` folder at the vault root (or in the first content
root) and said the app never moves an attachment alone. Since then ADR-028 rewrites links on any
move, and the owner (2026-12-10) wants files kept **next to the notes that use them**, visible in
the file tree so they can be reorganised, and a lighter, "email-like" way to add them: drop an image
and it shows; drop a PDF and it becomes a file chip, with no form left open.

What exists: `POST /api/attachments?vault=&name=` writes into `attachments/` of the root
(`attachments.rs`, A1b); `GET /api/attachments` lists every indexed allowed-type file (≤ 20 000);
`DELETE /api/attachments/{*path}` removes one; `vault.rs::Job` moves notes and folders and rewrites
links to everything that moved, attachments inside a moved folder included (`relink.rs`, the
`resolveAttachment` port). The tree (`utils/vault-tree.ts`) shows notes and folders only. The
editor writes `![](<note-relative path>)` for every upload; a PDF line is always an embed
(`PdfEmbed`); the image block shows its URL / alt / decorative form whenever the note is editable.

## Decision

1. **Storage (owner).** A new upload goes to `attachments/` **inside the folder of the note it is
   added to**: from `projects/plan.md` to `projects/attachments/`; a note at the vault root (or at
   the top of the first content root) uses that root's `attachments/`, as before. The upload route
   takes the folder: `POST /api/attachments?vault=&name=&folder=<vault-relative folder>`; the folder
   passes the same guards as any write (`join_relative`, no dot segment, `contained`, `writable` in
   the content roots, no symlinked component → 409 `symlink`) and the `attachments/` subfolder is
   created when missing. Without `folder` the route keeps ADR-026's target (older clients and
   scripts). Existing files under the root `attachments/` are **not migrated**, and the app never
   moves a file on its own (a note moved alone leaves its files where they are; ADR-028 rewrites its
   links to them).
2. **Links (unchanged rule, shorter result).** The note gets a note-relative path (ADR-026 § 2), so
   a new upload's link is `attachments/photo.png` with no `../`. Resolution is unchanged.
3. **An attachment moves or is renamed alone.** `PATCH /api/attachments/{*path}` `{ newPath }`,
   role `write`, JSON like every write, `Need::Ui`. It runs ADR-028's job with the attachment as
   the moved item (plan, stage, journal, rename with `rename_noreplace`, swaps, one snapshot) and
   rewrites the links to it vault-wide by the same oracle; same refusals (`hidden`, `symlink`,
   `exists`, `too-slow`, `move-failed`) plus `400 extension` when the new name changes the
   extension (the type was sniffed for it). Answer `{ path, links }`; events `moved`
   (`folder: false`) then `attachment` (the SPA's list refresh). *Technical choice:* one more
   route rather than accepting attachments on `PATCH /api/notes/{id}` (ids there are note ids
   without `.md`). Not relayed to a remote vault (405 like upload and delete): hidden there.
4. **The tree shows files.** *Technical choice:* the SPA merges `GET /api/attachments` (already
   cached per vault, refreshed on the `attachment` event) into the tree: file rows under their
   folder, and folders that hold only files. No new listing route. A file row opens the file (new
   tab) and has a row menu (Open, Copy link, Move to…, Rename…, Delete…) and drags like a note
   row (PRD-047 § 6).
5. **Special folders.** Any folder named `attachments` and the vault's templates folder
   ([[../../prd/PRD-049-templates|PRD-049]]) are *special folders*. They show by default (so their
   files can be moved); a **vault setting "Show special folders"** hides them and their content
   from the tree only (links, palette, search unchanged). *Technical choice:* a per-vault view
   preference kept in the browser (localStorage, like Rendered / Markdown), set in Settings →
   Vault; it needs no server change and works on remote vaults and for readers. It is therefore
   **not shared** by the vault's members (the templates folder is). The owner may move it to a
   vault entry field (shared by every member) later.
6. **Embed or link.** A line that is only a vault file reference is shown one of two ways, decided
   by the Markdown alone: **embed** `![alt](path)` / `![[target]]` (an image in the page, a PDF in
   the browser's viewer, as today) or **link** `[name](path)` / `[[target]]` / `[[target|name]]`
   (an **attachment chip**: type icon, name, size; opens the file). Converting toggles the leading
   `!` and nothing else, except that an empty text gets the file name when converting to a link
   (lossless, #217). A link inside a sentence stays an inline link.
7. **Drops never leave the editor.** The SPA cancels the browser's default for a file drag over the
   window (`dragover` / `drop` with `Files` in `dataTransfer.types`): a file dropped anywhere is
   ignored unless the editor takes it (the tree's own row drag keeps its type,
   `application/x-fluffmind-tree`). In the editor an image becomes an embed line, any other allowed
   type a link line (chip).

## Alternatives considered

| Alternative | Why rejected |
| ----------- | ------------ |
| Keep one root `attachments/` (ADR-026 § 1) | Owner: files next to their notes, one folder per directory. |
| One folder per note (`plan.assets/`, Typora style) | Owner chose one `attachments/` per directory; a per-note folder doubles the tree. |
| Migrate the root `attachments/` into note folders | Owner: no migration; a file used by several notes has no single home. |
| Move a note's files with it | A file may be used by other notes of the folder; links are rewritten anyway (ADR-028). |
| A server tree route listing notes and files | `GET /api/attachments` already lists them; one more route to gate and relay. |
| Accept attachments on `PATCH /api/notes/{id}` | Note ids carry no `.md`; one meaning per route is easier to gate and test. |
| Show / hide as a `fluffmind.toml` entry field | Admin-only in team mode and needs the remote probe; a view preference fits the browser (open to the owner). |
| A per-file display flag in frontmatter | Not portable; the `!` already says embed vs link in every Markdown tool. |

## Consequences

- **Positive**: notes and their files sit together on disk and on GitHub; links get shorter; files
  are visible and movable from the app with links kept; dropping a file feels like an email.
- **Negative**: many `attachments/` folders in a tree (the setting hides them); a vault now has two
  layouts (old root folder, new per-folder ones) until the user moves files; one more write route.
- **Constraint**: the new route gets a `need` class and rows in `tests/solo_lock.rs`,
  `tests/team_mode.rs` and `remote::proxied_route` (refused, 405); a file move goes through
  `vault.rs::Job` (never a plain rename) so links follow; any new drop target in the SPA must check
  the drag's type and leave files to the editor.

## References

- `crates/fluffmind-server/src/attachments.rs` (upload target), `vault.rs` (`Job`, `rename_noreplace`),
  `relink.rs`, `server.rs` (`need`, `proxied_route`, `csrf_safe`), `api.rs`
- `apps/web/app/utils/vault-tree.ts`, `utils/tree-menu.ts`, `composables/useTreeDrag.ts`,
  `composables/useAttachments.ts`, `utils/attachments.ts`;
  `packages/editor-blocks/src/components/blocks/ImageBlock.vue`, `PdfEmbed.vue`,
  `mdast-to-blocks.ts`, `slash-commands.ts`, `BlockEditor.vue`
- [[ADR-026-vault-attachments|ADR-026]], [[ADR-028-link-rewrite-on-move|ADR-028]]
