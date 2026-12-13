---
title: "feat(web): attachment files in the tree (open, move, rename, delete, drag) and \"Show special folders\""
status: done
priority: P1
updated: 2026-12-13
blocked_by: [media-1-server-folder-uploads-file-moves, tree-long-names, tree-root-new-menu]
---

Shipped: PR #268 (merged 2026-12-12). Board status reconciled on 2026-12-13.

Epic: [[epic-media]] · PRD [[../../prd/PRD-048-media-rework|PRD-048]] § 6 (tree) ·
ADR [[../decisions/ADR-029-attachments-next-to-notes|ADR-029]] § 3–5 · Plan
[[../../plans/PLAN-048-media-rework|PLAN-048]] (MR2). Size L. After [[tree-root-new-menu]]: both
edit `utils/tree-menu.ts` (owner, 2026-12-11: one after the other).

## Goal

Attachment files and `attachments/` folders show in the file tree and can be opened, moved,
renamed and deleted from there; a vault setting hides the special folders.

## Scope

- `DESIGN.md` first: a file row in `sidebar-row` (16px type icon: `i-lucide-image` /
  `i-lucide-file-text` for PDF; the **full file name**, `a.png`, with the fade of
  [[tree-long-names]]; a tooltip that **always** shows name and size, cut or not);
  "Show special folders" in Settings → Vault.
- `utils/vault-tree.ts`: build the tree from the notes and `useAttachments(vault)` paths (file
  nodes carry `path`, `size`); folders that hold only files appear; one alphabetical order (D3a).
  Tests.
- Special folders: a pure predicate (any segment named `attachments`; the templates folder,
  `templates/` by default, once [[templates-1-folder-setting]] gives it, else none) and a
  per-vault view setting (browser storage, the `useNoteView` pattern). **"Show special folders"
  checked (default): the templates folder and the `attachments/` folders are shown; unchecked:
  they are hidden**, with their content, in the tree only. **Every other folder always shows, even
  empty or holding only a special folder** (owner, 2026-12-11: otherwise no note could be added to
  it). The choice is **not shared** by members: each browser keeps its own (unlike the templates
  folder, a shared vault entry field).
- Settings → Vault toggle in `pages/settings/vault.vue`, also for a remote vault (the setting is
  local): that page renders only `SettingsRemoteVault` (`components/settings/RemoteVault.vue`)
  there, so put the toggle next to it, not inside it (Settings → Agents uses it too).
- Row menu `rowMenu('file', rights)` in `utils/tree-menu.ts`: Open (new tab), Copy link, then for
  writers on a local vault Move to…, Rename… (**the field edits the stem only; the extension is a
  fixed suffix, not editable**, owner 2026-12-11), Delete… (A2's confirm, `DELETE attachmentApi`).
  File row click opens the file in a new tab (`rel="noopener noreferrer"`). **Since
  [[media-5-in-app-viewer]] (2026-12-13)** a plain click opens it in the app's content view
  (`/v/<vault>/f/<path>`); ⌘/Ctrl- and middle-click keep the raw file in a new tab.
- "Copy link" copies Markdown that links the file, as a note row copies `[[id]]`, never its URL:
  `attachmentLink('', path, attachments)` (`[[name]]`, `[[path]]` when the name is not unique, a
  Markdown link with the encoded vault path when the name holds `# | [ ] ^`).
- Drag: `useTreeDrag` takes file rows (same type `application/x-fluffmind-tree`, same targets);
  Move to… and drag call `PATCH attachmentApi(vault, path)` `{ newPath }` through
  `useShell().relocate` (toasts, `moveSummary`, refusals; `tree.refused.extension` EN/FR for the
  server's `400 extension`).
- Remote vaults: file rows show (read only: Open, Copy link); no move, rename, delete or drag.
- `apps/web/AGENTS.md` § App shell: file rows, special folders.

## Acceptance

- [ ] A vault with `projects/attachments/a.png` and root `attachments/b.pdf` shows both folders and
      the files `a.png` and `b.pdf`; a file row's tooltip shows name and size; clicking `a.png`
      opens it in a new tab.
- [ ] Drag `a.png` onto `archive`, or Move to… `archive/attachments`: moved, links rewritten (toast
      "N links updated"), the image still renders in its note.
- [ ] Rename `a.png`: the field holds `a`, `.png` is shown and cannot be edited; typing `c` gives
      `c.png`. Delete… asks and removes it.
- [ ] "Show special folders" unchecked: no `attachments` folder in the tree, notes unchanged, and
      `projects/` (holding only `attachments/`) still shows and takes "New note here"; checked
      again: back; the choice survives a reload, per vault.
- [ ] A `read` member and a remote vault: file rows with Open and Copy link only, nothing drags.
- [ ] `cda-design-loop` 375 / 768 / 1440, both themes (see § Visual review); `pnpm lint`,
      `typecheck`, `test` green.

## Guard tests

- Vitest: tree build with files and file-only folders, the special filter (a folder holding only
  `attachments/` stays), `rowMenu('file', …)` per role and remote.
- Playwright (`e2e/parity/tree-move.spec.ts`): drag a file row onto a folder (bytes of the linking
  note read from disk), the setting hides `attachments/` and keeps its parent.

## Visual review

Owner (2026-12-11): the visual review (`cda-design-loop`) and an app-only conditional `test.skip`
are **decided per PR**, with no blanket waiver: if either cannot run, ask on that PR.

Known gap on the NixOS dev host: Playwright's downloaded Chromium cannot start
(`libglib-2.0.so.0` and `libgobject-2.0.so.0` not found), no other Chromium is installed and
`flake.nix` provides none, so the design-loop screenshots and `pnpm run test:parity` cannot run
there (`test:parity` itself was not tried). Fix: [[playwright-nixos-host]].
