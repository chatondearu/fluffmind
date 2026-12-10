---
title: "feat(web): attachment files in the tree (open, move, rename, delete, drag) and \"Show special folders\""
status: backlog
priority: P1
updated: 2026-12-10
blocked_by: [media-1-server-folder-uploads-file-moves, tree-long-names]
---

Epic: [[epic-media]] · PRD [[../../prd/PRD-048-media-rework|PRD-048]] § 6 (tree) ·
ADR [[../decisions/ADR-029-attachments-next-to-notes|ADR-029]] § 3–5 · Plan
[[../../plans/PLAN-048-media-rework|PLAN-048]] (MR2).

## Goal

Attachment files and `attachments/` folders show in the file tree and can be opened, moved,
renamed and deleted from there; a vault setting hides the special folders.

## Scope

- `DESIGN.md` first: a file row in `sidebar-row` (16px type icon: `i-lucide-image` /
  `i-lucide-file-text` for PDF, name with the fade of [[tree-long-names]], size in the tooltip);
  "Show special folders" in Settings → Vault.
- `utils/vault-tree.ts`: build the tree from the notes and `useAttachments(vault)` paths (file
  nodes carry `path`, `size`); folders that hold only files appear; one alphabetical order (D3a).
  Tests.
- Special folders: a pure predicate (any segment named `attachments`; the templates folder once
  [[templates-1-folder-setting]] gives it, else none) and a per-vault view setting (browser
  storage, the `useNoteView` pattern), default **shown**; off removes those folders and their
  content from the tree only. The choice is **not shared** by members: each browser keeps its own
  (unlike the templates folder, a shared vault entry field).
- Settings → Vault toggle in `pages/settings/vault.vue`, also for a remote vault (the setting is
  local): that page renders only `SettingsRemoteVault` (`components/settings/RemoteVault.vue`)
  there, so put the toggle next to it, not inside it (Settings → Agents uses it too).
- Row menu `rowMenu('file', rights)` in `utils/tree-menu.ts`: Open (new tab), Copy link, then for
  writers on a local vault Move to…, Rename… (name only; extension kept, typed extension change →
  "Keep the .png extension"), Delete… (A2's confirm, `DELETE attachmentApi`). File row click opens
  the file in a new tab (`rel="noopener noreferrer"`).
- "Copy link" copies Markdown that links the file, as a note row copies `[[id]]`, never its URL:
  `attachmentLink('', path, attachments)` (`[[name]]`, `[[path]]` when the name is not unique, a
  Markdown link with the encoded vault path when the name holds `# | [ ] ^`).
- Drag: `useTreeDrag` takes file rows (same type `application/x-fluffmind-tree`, same targets);
  Move to… and drag call `PATCH attachmentApi(vault, path)` `{ newPath }` through
  `useShell().relocate` (toasts, `moveSummary`, refusals; `tree.refused.extension` EN/FR).
- Remote vaults: file rows show (read only: Open, Copy link); no move, rename, delete or drag.
- `apps/web/AGENTS.md` § App shell: file rows, special folders.

## Acceptance

- [ ] A vault with `projects/attachments/a.png` and root `attachments/b.pdf` shows both folders and
      files; clicking `a.png` opens it in a new tab.
- [ ] Drag `a.png` onto `archive`, or Move to… `archive/attachments`: moved, links rewritten (toast
      "N links updated"), the image still renders in its note; Rename to `c.png` works, to `c.jpg`
      is refused with the sentence; Delete… asks and removes it.
- [ ] "Show special folders" off: no `attachments` folder in the tree, notes unchanged; on again:
      back; the choice survives a reload, per vault.
- [ ] A `read` member and a remote vault: file rows with Open and Copy link only, nothing drags.
- [ ] `cda-design-loop` 375 / 768 / 1440, both themes; `pnpm lint`, `typecheck`, `test` green.

## Guard tests

- Vitest: tree build with files and file-only folders, the special filter, `rowMenu('file', …)`
  per role and remote.
- Playwright (`e2e/parity/tree-move.spec.ts`): drag a file row onto a folder (bytes of the linking
  note read from disk), the setting hides the folder.
