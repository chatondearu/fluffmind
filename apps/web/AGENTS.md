# Agent instructions — apps/web

See the root `AGENTS.md` first, the root `DESIGN.md` (design system) for any UI work,
and `foam/product/design-rationale.md` for the architecture rationale. This file covers
this app specifically.

## What this app is

The Nuxt **SPA source** of Fluffmind (`ssr: false`). `pnpm build` (`nuxt generate`) writes
`.output/public`, which the Rust binary (`crates/fluffmind-server`) embeds and serves with its
API. There is no `server/` directory and no Nitro runtime in production (PLAN-043 R8): never
add a server route here — an API is a route in the binary (`api.rs` and its siblings), with
a class in `server.rs::need` and a row in its route-table tests.

- `nuxi dev` proxies `/api` to `FLUFFMIND_CORE_URL` (default `http://127.0.0.1:8788`): run
  `cargo run -p fluffmind-server -- serve --vault <folder>` next to `pnpm run web:dev`.
- The binary serves its own sign-in, invitation, set-password, lock and forward-auth refusal
  pages (`crates/fluffmind-server/src/lock.html`, the prototype's lock card since UI-8); the
  SPA only runs once a request is allowed, so a lock or sign-in change is a binary change.
  Every write must be JSON (CSRF guard): a call without a body sends `body: {}`.
- API answer shapes live in `app/utils/vault-types.ts` (the former Node server's shapes, kept
  by the binary: `GET /api/notes`, `/api/notes/:id`, `/api/graph`).
- Live updates: `useVaultInvalidate` opens `EventSource('/api/events?vault=<id>')` and
  reopens it with backoff once the browser gives up (an HTTP error: an offline remote vault's
  502, RS4), then asks for one `index` refresh (`vaultEvents`, with its tests).

## Conventions

- Import convention: **extensionless** relative imports (`./vault-tree`, not
  `./vault-tree.ts`) — this app's own generated tsconfig doesn't set
  `allowImportingTsExtensions` (unlike `packages/*`, see root `AGENTS.md`).
- Importing from `@fluffmind/design-system`: use the plain package entry
  (`@fluffmind/design-system`) for tokens/the Uno preset, and the
  `@fluffmind/design-system/src/components` subpath specifically for Vue components.
  Don't import both from the same barrel — see that package's `AGENTS.md` for why.
- Pages: standard Nuxt file-based routing under `app/pages/**/*.vue`. Catch-all routes (note
  ids contain slashes) use the `[...param]` naming, e.g. `app/pages/v/[vault]/n/[...slug].vue`.
- `pages/dev/*` (the components demo) exists in `nuxi dev` only, never in a build.

## App shell (PRD-044 UI-3)

- `layouts/default.vue` is the shell (sidebar `VaultSidebar.vue`, `components/shell/*`, the
  "Linked notes" rail, the mobile bottom bar and drawer), its vault parts mounted per vault;
  a page without the shell (lock, onboarding: UI-8) sets `definePageMeta({ layout: 'bare' })`.
  The layout owns the one `<main id="main">`: a page renders a `<div>` (or
  `<section class="pane">` regions), never its own `main`.
- Every UI API call names its vault: `vaultApi(vault, path)` / `noteApi(vault, id)`
  (`composables/useVaultRoute.ts`) add `?vault=<id>`; the Rust front door checks the role on
  that vault. Take the vault from the page (a prop, the route) when the call starts, never
  from "the current route" later, so a late save cannot land in another vault.
- A page whose URL names no vault (`/`, `/settings/…`, the old `/graph`, `/notes/…` URLs) uses
  the last vault visited, else the session's first vault (`useVaultId`, empty until
  `/api/vaults` answers; the shell's vault parts wait for it). Never a fixed id: a fresh
  install's vault is `notes`, not `default` (the Coolify 404s, `e2e/parity/first-load.spec.ts`).
- Shared state: `useShell()` (tabs per vault and the last note per vault in localStorage,
  the split pane, the note dialogs), `useVaults()` (`/api/vaults`, `/api/session`),
  `useVaultNotes(vault)` (one shared list per vault, fetched again on each mount: a `useFetch`
  key whose components had all unmounted came back empty), `usePins(vault)` (R5c per-user
  pins). Content pages sit in `ShellPage` (the one page container; `wide` for a board) under
  a `ShellPaneHeader`.
- Pure helpers (tags, default note, wikilink resolution, tabs) live in `utils/shell.ts`
  with their tests.
- The tree row menu (PRD-047 D1a, card M2): one items list, `components/shell/RowMenuItems.vue`
  (order and rights: `utils/tree-menu.ts` `rowMenu` / `vaultRights`, with tests), opened by the
  row's `⋯`, a right-click and a 500 ms long press (`FluffmindContextMenu` in `VaultTreeItem`);
  the top bar's note `⋯` (`NoteMenu`) shows the same note items. A reader gets no writing item
  and a folder row no menu; a remote vault writes only `online`, and Move to… / Rename need its
  `server.relink` (Q1). Move to… is the palette's `folder` mode (`usePalette().open('folder',
  { moving, onPick })`: with the vault's `roots` (content roots), only folders in them, the
  first being "Vault root", Q4). Rename is by name only (Q3). Moves go through
  `useShell().relocate`: every editor of the vault saves first (`composables/useOpenNotes.ts`
  `flushVault`: the move may rewrite any note's links); one under the item still unsaved stops
  it, one elsewhere asks "Move anyway?" (`askMove`, in `NoteDialogs`); a delete saves the
  item's own (`flushNotes`). Then `itemMoved(vault, from, to | null, folder)`: tabs, split,
  URL, recent and last note, open folders (`useVaultTree` `moveExpanded`). The sidebar's event
  stream calls `vaultEvent`: a `moved` event runs `itemMoved` in every window (a timed-out call
  is followed too), a `note-write` bumps `changedNotes` and an `index` `changedVaults`, and
  `NotePane` reloads a clean editor whose file hash changed, or closes a clean pane whose note
  is gone (404: deleted elsewhere); a dirty one keeps its text and its save gets the 409
  (`gone`: `note.gone`). The answer's `links` and refusals read through `moveSummary` /
  `refusal` (`tree.skipped.*`, `tree.refused.*`: a new reason the binary gives needs its
  sentence there, EN and FR; a literal `|` in a message is `{'|'}`, else vue-i18n cuts it as a
  plural). Drag and drop (card M3, `composables/useTreeDrag.ts`, provided by `VaultSidebar`):
  `(pointer: fine)`, not on mobile, and `vaultRights().move` only; a row drags (type
  `application/x-fluffmind-tree`, never text), a folder row or the root zone (the "Notes" header,
  and the "Vault root" zone shown under the tree while dragging: the first content root) takes it
  when `utils/palette.ts` `moveTarget` allows (the same rule as Move to…'s list), then
  `useShell().moveInto` (Move to…'s path). Blink sends `dragover` from the second move over an
  element on: a Playwright check of a highlight moves twice. Browser checks: the app-only
  `e2e/parity/tree-move.spec.ts`; user guide `apps/docs/guide/organise-notes.md`.

- File rows and special folders (card MR2, ADR-029 § 3–5): `useVaultTree` builds the tree from
  the notes and `useAttachments(vault)` (`utils/vault-tree.ts`: a `file` node carries `path` and
  `size`, keyed apart from a note of the same name; a folder holding only files appears; notes and
  files sort together by name after the folders). `VaultTreeItem` renders a file as a link to
  `attachmentApi` (`target="_blank"`, `noopener noreferrer`) with its full name and an always-on
  tooltip (`ShellRowName` `tip`: name · size); a plain left click is taken and opens the media
  page instead (card media-5), so ⌘/Ctrl-, Shift- and middle-click keep the browser's handling
  (the raw file in a new tab or window). `rowMenu('file', rights)`: Open, Copy link
  (`attachmentLink('', path, list)`, never a URL), and Move to… / Rename… / Delete… only with
  `VaultRights.files` (a writer on a local vault: the relay refuses attachment writes). The
  file flows through `relocate` / `moveInto` / `moveTo` / `useTreeDrag` as a `file` flag: `PATCH
  attachmentApi` `{ newPath }`, then the attachment list and the note list are fetched again (no
  tab, pin or URL names a file). Rename edits the stem only (`tree-menu.ts` `splitFileName`,
  `renamedFilePath`; the extension is a fixed suffix in `NoteDialogs`). "Show special folders"
  (`composables/useSpecialFolders.ts`, localStorage per vault, on by default; Settings → Vault via
  `SettingsSpecialFolders`, also on a remote vault) hides `isSpecialFolder` folders (any
  `attachments` segment, the vault's templates folder) and their content; their non-special
  ancestors always stay. A new server `reason` for a file move (`extension`) needs its
  `tree.refused.*` sentence. Browser check: the MR2 test of `e2e/parity/tree-move.spec.ts`.
- Media page (card media-5, DESIGN.md `media-view`): `pages/v/[vault]/f/[...path].vue`,
  `filePath(vault, path)` (`useVaultRoute`). Its param is `path`, not `slug`: `useShell`
  `currentNote` stays null there (no rail, tab or note state); `currentFile` gives the shown file
  (the sidebar's `activeFile`: the row's `aria-current`, its folders opened). A path with an
  empty, `.` or `..` segment or one starting with a dot (`utils/attachments.ts`
  `safeVaultPath`) renders nothing but "File not found". The page reads the size from
  `useAttachments(vault)`, whose `error` keeps the list's last refusal: a relayed `502 { reason,
  server }` is `ShellRemoteUnavailable` (RS5), never "File not found"; an image failing to load
  fetches the list again, so a remote server going away reads the same. Otherwise not in the
  list, or failing to load, is the "File not found" empty state. An image is an `<img>` (an SVG
  too, never inline) in a zoom `button` (one name, `aria-pressed`); a PDF is `PdfEmbed` from
  `packages/editor-blocks` (its `pdf-frame` / `attachment-card` styles live in that component, so
  they load without an editor; the page calls `provideEditorTranslate`). `ShellMediaActions`
  holds the row's actions with the same rights (`rowMenu('file', …)`, the vault's rights from
  `tree-menu.ts` `rightsIn`, as `RowMenuItems`; below 768px rendered after the file).
  `useShell().fileMoved(vault, from, to | null, folder)` keeps the URL on the file: called by
  `relocate` for a file, by `itemMoved` (a folder move, the `moved` event) and by the file delete
  in `NoteDialogs` (then the vault home, the file's folder open). The viewer is
  `components/shell/MediaPane.vue` (`pane` 0: the media page, 1: the split's right pane).
- Split kinds (card media-6): `useShell` `state.splitKind` is `note` or `file` (`split` then holds
  an attachment path). `openSplit(vault, id, file)` opens a file on the right only next to a note
  (C1.1); with no note on the left, or below 768px where the split is hidden (`tree-menu.ts`
  `splitOpens`, card `split-narrow-open-in-place`), it opens in place (the note or media page). The note page renders
  `ShellMediaPane` for a file split. Ways in: a file row's Alt-click (`VaultTreeItem`), its menu's
  `split` item (`rowMenu('file')`; `ShellMediaActions` has no action for it), and Alt-click on an
  editor element carrying `data-vault-file` (the image block's `<img>`, the attachment chip, the
  PDF's "Open" link, an inline file link: `inline-dom.ts` `renderAttachmentLink`; `NotePane`'s
  capture click). The same handler gives every such element a plain click → the media page (the
  right pane from pane 1; card `inline-file-link-alt-click`, owner decision 2026-12-13); ⌘/Ctrl-,
  Shift- and middle-click open the raw file in a new tab (a link's own href; the image, no link,
  through `window.open`, middle-click on `auxclick`). The rule is `utils/attachments.ts` `fileOpen`,
  shared with Markdown mode's `openSourceLink`. `splitMoved` follows the split by kind:
  `itemMoved` for a note, `fileMoved` for a file (a rename, a folder move, the `moved` event, a
  delete closes it). A file split holds no view mode (`otherPaneInVault` gets no split then).
  Like a note split it is session state, not kept across a reload. Browser check: the media-5
  and media-6 tests of `e2e/parity/tree-move.spec.ts`; a remote vault's offline state:
  `e2e/parity/remote.spec.ts`.

## HTML pages (ADR-033)

- `useVaultTree` adds `usePages(vault)` (`GET /api/pages`) to the tree as `html` rows: a link to
  `htmlPagePath` (`/v/<vault>/p/<path>`), no menu, no drag. The route param is `page`, so the shell
  takes it for neither a note nor an attachment. `useShell().fileMoved` follows it on a folder move
  (the page list first) or delete.
- `components/shell/HtmlPage.vue`: the label outside the frame, then an `iframe` with
  `utils/html-page.ts` `PAGE_SANDBOX` and `allow=""`. Never add `allow-same-origin` (it removes the
  sandbox on the app origin); no `postMessage` listener yet. Over `MAX_PAGE_BYTES`, no frame.
  Browser check: `e2e/parity/html-pages.spec.ts` (app only).
- Editing (card html-pages-edit, ADR-030 amended): a writer (`rightsIn(...).write`, vaults loaded; a
  reader or a remote vault that is not `online` gets no toggle and never loads the chunk) switches
  `HtmlPage.vue` between View (the frame) and Edit (`components/shell/HtmlEditor.vue`, the second and
  last component allowed to import CodeMirror besides `SourceEditor.vue`; its editor is
  `utils/source-view/html.ts`, a lazy chunk with `@codemirror/lang-html`). The toggle and Save sit at
  the top, below 768px after the content. The editor stays mounted (hidden) in View so unsaved text
  and undo survive a switch; the frame is rebuilt on each switch back. It reads the page with
  `$fetch.raw` as bytes (`ETag` = the base hash), decodes UTF-8 only (`decodePage`), and edits with the
  file's own line ending (`lineEnding`, `EditorState.lineSeparator`, text read by `sliceDoc`); a file
  that mixes line endings, or is not UTF-8, shows why and stays viewable. A failed chunk is a message,
  never a textarea. Save is explicit (button, ⌘/Ctrl+S, `useLeaveGuard` + `onWindowClose`; no
  autosave): `PUT` with the hash, the answer's `contentHash` is the next base; refusals are
  `saveRefusal` → `htmlPage.edit.error.*` (a 409 offers Reload, which drops the edit), a relayed
  remote failure is `ShellRemoteUnsaved` with Try again. A `page` event refreshes the pages list, not
  the notes tree (`useVaultTree`). Tests: `utils/html-page.test.ts`, `utils/source-view/html.test.ts`.
- Public link (card html-pages-share, ADR-033): "Share…" in the same bar opens
  `components/shell/PageShare.vue`, offered by `utils/page-links.ts` `canShare` (owner of a local
  vault, never on an open instance). The URL is shown once, in the dialog, never in a toast. The
  public wrapper page is the binary's (`page_link.html`), not the SPA's.

## Note templates (PRD-049)

- "New note from template…" (folder row) and "From template…" (root "+") call
  `useShell().newFromTemplate`: the palette's `template` mode lists `templatesApi(vault)`
  (`GET /api/vaults/{vault}/templates/files`, not the notes list: a template with `date: {{date}}`
  is not indexed), a pick reads the raw text, `utils/templates.ts` `expandTemplate` fills the
  variables, `utils/daily-note.ts` `fromTemplate` drops `foam_template`, and `newNote(vault, dir,
  content)` writes `untitled`. Rows and variables are pure, with tests. A remote server without
  the routes (403 / 404) gets "This server is too old for templates". User guide:
  `apps/docs/guide/templates.md`; browser check: the templates test of
  `e2e/parity/tree-move.spec.ts`.
- `/template` (card T3): `BlockEditor`'s `template` prop (given by `NoteEditor` to writers only;
  top-level editor only, not a callout's) offers the slash entry (`filterSlashCommands`
  `can.template`). `NoteEditor.pickTemplate` opens the palette's `template` mode with `insert`
  ("Insert which template?"), reads the raw text, `expandTemplate` with the note's title,
  `fromTemplate`, merges the frontmatter (`utils/templates.ts` `mergeFrontmatter`, on `yaml`
  Documents: D2/D3, a note's `title` kept, copied when it has none: D13) into the `frontmatter` ref and answers the body
  (without its leading `# ` heading when the note has a title: `withoutTitleHeading`, D14); the
  editor parses it into blocks after the line (an empty `/template` line is replaced) and emits
  `template-inserted` with their ids. The editor has no history: the toast's Undo (design
  system `useToast().show(…, 'info', { label, run })`) removes those blocks and `undoMerge`s the
  keys. On disk the note's untouched keys stay as written (`parser.rs` `patch_note_file`); a
  changed key keeps its trailing comment and its list's flow / block style (D17). Browser check: the `/template` test of
  `e2e/parity/tree-move.spec.ts`.

## Command palette (PRD-044 UI-4)

- One palette for `⌘K`, `⌘O`, "Switch vault…", "Open a note to the right…" and the editor's
  `[[` picker: `usePalette().open(mode, { onPick, onCancel })`, rendered by
  `components/shell/CommandPalette.vue` (mounted per vault in the layout). The result list is
  pure (`utils/palette.ts`, with tests); body matches come from `GET /api/search?q=`.
- The editor's `inline-prompt` goes through `ShellInlinePrompt`: a note link opens the
  palette's link mode, a web link asks for its URL. `⌘K` belongs to the palette, also in the
  editor.

## Note page (PRD-044 UI-5)

- `components/shell/NoteEditor.vue`: icon, the `h1` title (plain text, Enter goes to the first
  block), `NoteProperties` (rows of the frontmatter; edits write the YAML through the save),
  the live-preview `BlockEditor` (focused line = its Markdown, see
  `packages/editor-blocks/src/line-block.ts`), or the whole file in Markdown mode.
- Markdown mode (ADR-030, card `markdown-source-view`) is `components/shell/SourceEditor.vue`
  (`v-model` = the file text, `readonly`, `label`), for notes and boards: the old textarea
  (`.md-source`) until the lazy `utils/source-view/` chunk loads (kept if the import fails), then
  CodeMirror 6 (GFM from `@lezer/markdown`, YAML frontmatter, fence languages from
  `language-data`, each its own chunk; wikilink / embed / callout / tag marks, `matchers.ts`; the
  frontmatter fold `frontmatter.ts`; the ⌘F panel `search-panel.ts`; the theme from DESIGN.md
  `syntax`, `theme.ts`; link opening: ⌘/Ctrl-click, ⇧ new tab, Alt-click right pane, ⌘Enter on
  the caret's link, `matchers.ts` `linkAt`, through the `openSourceLink` opener `NotePane`
  provides, the Rendered mode's rules; `[[` typed outside code and frontmatter (not before a `]]`, not while composing) asks `SourceEditor`'s `pickLink`,
  which `NoteEditor` / `NoteBoard` answer through `ShellInlinePrompt`'s `reference` kind, the
  Blocks `[[` picker and text). A text set from outside (a reload) does not emit; edits emit on every
  change. Only those two places may import `@codemirror/*` / `@lezer/*` (ESLint, both configs);
  not `@codemirror/lang-markdown`: language-data loads it for a `md` fence, and its `markdown()`
  would pull HTML, CSS and JavaScript into the chunk (budget ≤ 150 KB gzip, ADR-030 § 4). The
  note page is wide in Markdown mode (`NotePane`). Icons drawn from `.ts` go in `uno.config.ts`'s
  `safelist`. Tests: `utils/source-view/*.test.ts` (Vitest, the component on happy-dom with
  `vitest.config.ts`'s Vue plugin), `e2e/parity/source-view.spec.ts` (app only); parity specs read
  the source with `expectSource` (textarea or view).
- Markdown mode's frontmatter (PRD-049 D17, card `note-frontmatter-source-fidelity`): `NoteEditor`
  keeps `writtenFrontmatter` (`utils/note-source.ts` `WrittenFrontmatter`: the read's
  `frontmatterText` and the properties it read as, set again by each save's answer and by
  `switchToBlocks`); `switchToSource` shows that text byte for byte while the properties still
  equal its `data`, else rebuilds the YAML (`noteSourceText`). A save from Markdown mode sends
  `frontmatterText` (`splitNoteSource`; `utils/note-autosave.ts` `saveFields`), not the parsed
  object; the binary writes it as typed or refuses it (`bad-frontmatter`: `note.frontmatterRefused`,
  the text stays in the editor). A read without the field (an older remote server) keeps the
  old path: the properties. Browser check: `e2e/parity/frontmatter-save.spec.ts` (app only).
- Code blocks in Blocks mode (card `code-block-highlighting`, ADR-030 § 1, DESIGN.md `code-block`):
  `NoteEditor` gives `BlockEditor` a `highlight` host (`CodeHighlight`, `(code, lang) =>
  Promise<{ text, role }[][] | null>`), a dynamic `import()` of `utils/source-view/highlight.ts`
  (`@lezer/highlight` `highlightCode` over the fence's `language-data` grammar; the tag → `syntax`
  role map is `syntax.ts`, shared with the source view's `theme.ts`; each role's look is the one
  `ROLE_STYLE` of `packages/editor-blocks/src/code-highlight.ts`, which both use). `CodeBlock.vue`
  asks it while unfocused (latest answer wins, an answer for another text never shows) and draws
  the tokens as DOM text (`syntax-<role>` class, `ROLE_STYLE` inline style) in a layer over its
  editable text, made transparent: clicks, selection and copy go to the editable text, never the
  line numbers (2+ lines, ≥ 768px). Focused: plain editing, the gutter as it was at focus time kept
  as padding (a 2nd or 10th line typed never moves the text). No host or a `null` answer: plain text.
- View state lives in `composables/useNoteView.ts` (module state, usable from key handlers):
  Rendered / Markdown per vault, note width, the left pane's save state (top bar) and its
  headings (the rail's Outline). `⌘⇧M` and "Show Markdown" change the vault's mode.
- Attachments (ADR-026, card A2): `NoteEditor` gives `BlockEditor` an `EditorFiles` host
  (`files` prop): image lines resolve through `utils/attachments.ts` (`resolveAttachment`,
  PRD-046 § 6) against `useAttachments(vault)` (`GET /api/attachments`, refreshed on an
  `attachment` event); a writer uploads by paste, drop, the slash menu's "Image or file" and
  "Attach file" (`useAttachTarget`: the top bar, the mobile `⋯` menu), and deletes from the image
  block's menus after a confirm (slash `/image`, `/media` since MR4). Since MR3 (ADR-029 § 1, 7) every upload names the note's folder
  (`utils/attachments.ts` `uploadPath`: `&folder=<note's folder>`, none for a root note), so the
  file lands in `<folder>/attachments/` and the line is `![](attachments/x.png)` for an image, or
  `[x.pdf](attachments/x.pdf)` (the stored name, `files.ts` `fileLinkBlock`) for any other file.
  Card A3:
  a vault PDF line is `PdfEmbed` (the browser's viewer in an un-sandboxed `iframe`, or the
  `attachment-card` below 768px and where `navigator.pdfViewerEnabled` is false, as in headless
  Chromium), with "Open" and a writer's "Delete file"; a wikilink or relative Markdown link with an
  attachment extension resolves by the attachment rules (`PreviewLinks.attachment`) and opens the
  file in a new tab (`NotePane` never creates a note for it); `[[` typed in a line (prompt kind
  `reference`, answered as the Markdown to write) lists matching files under "Attachments" from
  the cached list (`cachedAttachments`) and writes `attachmentLink`: `[[name]]`, `[[path]]`, or a
  Markdown link with an encoded path when the name holds `# | [ ] ^`; the note-only pickers (note
  link block, slash "Link to note", toolbar) list no files. Upload errors are `role="alert"`
  toasts (`editor.upload.*`: the size and type pre-check, then the binary's status). Browser
  checks: the app-only `e2e/parity/attachments.spec.ts` (A3, and A4's paste, drop, button,
  reload, `read` member, refusals); user guide `apps/docs/guide/attachments.md`.
- Card MR0 (PRD-048 § 6): `plugins/drop-guard.client.ts` takes a file drag nobody took on
  `window` (`utils/drop-guard.ts`: `Files` in `dataTransfer.types` and not `defaultPrevented`:
  `preventDefault()`, `dropEffect = 'none'`; never `stopPropagation`), so a file dropped outside
  the editor never opens in place of the app. A drop handler of its own must `preventDefault()`
  to keep its drop. The image block (`ImageBlock.vue`, DESIGN.md `image-block`) shows the image
  only at rest; its root is focusable (`role="group"`, named by `image-block.ts`
  `imageBlockName`) and is its keyboard surface (`surface.focus()`), and its fields show while
  focus is in it. Its keys are `imageBlockKey`: ⌘/ and Enter anywhere in it, ↑ / ↓ and
  Backspace / Delete on the root only. The block menu starts with "Edit" for an image
  (`blockMenuCommands`, the surface's `edit()`: alt text, URL for a PDF); a missing alt text is
  help text, not an error. Browser check: the MR0 test of `e2e/parity/attachments.spec.ts`.
- Card MR3 (ADR-029 § 6): a paragraph that is only a link to a vault file (`[text](path)`,
  `[[target]]`, `[[target|text]]`, an attachment extension, one line) is a `file` block
  (`mdast-to-blocks.ts` `fileLinkToBlock`), written back from its `raw` source byte for byte; a
  link in a sentence stays inline. `FileBlock.vue` shows it as an `AttachmentChip` (DESIGN.md
  `attachment-chip`; `files.ts` `fileView` → the host's `resolve`, which gives an image's size
  too): name (link text, else file name) and size, the whole chip a link to the file in a new
  tab, unresolved the `broken-embed` look. Its root is the keyboard surface with the image
  block's keys (`imageBlockKey`; on the link only ⌘/, so Enter opens the file). Its block menu
  is "Edit", "Embed", "Delete file" (a writer on a local vault: `EditorFiles.remove`, the same
  confirm) and "Delete block"; it is never turned into a text block. Browser check: the MR3 test
  of `e2e/parity/attachments.spec.ts`.
- Card MR4 (PRD-048 § 6, § 12): embed or link. `packages/editor-blocks/src/embed.ts` is pure:
  `toggleEmbed(source)` adds or removes the leading `!` of `[t](p)`, `[[t]]`, `[[t|x]]` (an empty
  text gets the file name when it becomes a link; a sized `![[x|300]]` is refused),
  `toggleFileBlock` (an image block ↔ a file block, same id, only when the line reads back as the
  other kind: no web image), `fileMenuItems` (writer: Edit, Show as embed / link, Open, Delete
  file; reader: Open) and `editFileBlock` (the chip's Edit form: link text and path, written in
  the line's own form). `FileActions.vue` wraps the image / PDF / chip root in Reka's
  `FluffmindContextMenu` (right-click, long press, the context-menu key) next to a `⋯`
  (`FluffmindMenu`, DESIGN.md `block-more`); an item runs on `close-auto-focus` and gives the focus
  back to the line (`BlockEditorContext.toggleFile`). The block menu lists only the conversion
  that applies (`blockMenuCommands` `toggle`: "Embed" / "Link"). Slash: `/image` (upload, the
  picker's `accept` = images), `/media` (upload, any type), both only where the host can upload;
  `/embed` wherever there is a files host (remote vaults too): it embeds a file link written after
  it, else asks the host (`inline-prompt` kind `embed`): `ShellInlinePrompt` opens the palette's
  `file` mode (`utils/palette.ts` `fileItems`: the cached attachment list, the note's folder and
  its `attachments/` first, then by path, `fuzzyMatch` on the path) and answers `relativeLink`; the
  line becomes `![](<note-relative path>)`. Browser check: the MR4 test of
  `e2e/parity/attachments.spec.ts`.
- The editor's strings are the app's `editor.*` messages: a page mounting `BlockEditor` calls
  `provideEditorTranslate` (the package shows the key when nobody does).
- "Today's note": `utils/daily-note.ts` (Foam template variables, `foam_template.filepath`,
  journal fallback), the template from `GET /api/daily-template`; `daily-note.core.test.ts`
  runs it against the binary on `utils/fixtures/foam-vault`.

## Graph (PRD-044 UI-6)

- `components/GraphView.vue` is a plain SVG (ADR-023, no graph library): `utils/graph-layout.ts`
  is the prototype's force layout, run once on the notes sorted by id (the `graph` screenshot
  depends on it: change it together with `prototypes/ui-redesign/app.js` until UI-10), and the
  `viewBox` the zoom buttons change. Positions are computed once per vault: a filter only hides
  or dims, never lays out again; above 300 notes d3-force runs with `layoutTicks(n)` steps
  (keep that bound: 5000 notes took 4 s before it). Filters sit over the graph, below it on mobile (rendered
  after it there, so the focus order follows). The rail's local graph is `NoteRail.vue`.

## Boards (PRD-044 UI-7)

- A Kanban note (`kanban-plugin` in its frontmatter) is `components/shell/NoteBoard.vue` on its
  note URL: the board in the wide page container, or in Markdown mode (the vault's
  Board | Markdown, `useViewMode`) the whole file in the source view (`SourceEditor`, § Note
  page). `/boards/<id>` only redirects.
- Edits save themselves (`composables/useBoardAutosave.ts`): debounced like notes, one `PUT`
  at a time, each write after the first sending `expectedContentHash`, so a change made
  elsewhere is a 409 shown to the user, never overwritten.
- Board edits are pure functions in `utils/board.ts`. Use the body helpers of
  `@fluffmind/kanban` (`parseKanbanBody`, `serializeKanbanBody`): its full-file helpers use
  gray-matter, which needs Node's `Buffer` and throws in the browser.
- Card text goes through `writeInlinesToDom` (DOM text and chips, never HTML); tag chips and
  wikilinks are opened by `NotePane`. Moving a card from the keyboard: its `⋯` menu,
  "Move to <column>" (said in a live region, the focus stays on the card's `⋯`). Leaving a
  board whose Markdown YAML does not parse asks first (nothing saves it meanwhile).
- Markdown mode's frontmatter is the note's (PRD-049 D17, card `board-markdown-source-fidelity`):
  `NoteBoard` keeps `written` (`WrittenFrontmatter`, set by each save's answer through
  `useBoardAutosave`'s `onSaved` and by `showBoard`), shows it with `noteSourceText`, and its
  `BoardFile` carries `frontmatterText` (Markdown mode's as typed; the board's own edits send the
  written text back while the properties still equal its `data`), which `useBoardAutosave` sends
  instead of `frontmatter`. A save's answer never replaces a newer text typed since it was sent
  (`utils/note-source.ts` `writtenAfterSave`). A refusal (`bad-frontmatter`) shows
  `board.frontmatterRefused`, the text kept. A read without the field keeps the properties path. Browser check: the board test of
  `e2e/parity/frontmatter-save.spec.ts` (app only).

## Onboarding (PRD-044 UI-8)

- `pages/onboarding.vue` (layout `bare`, which owns `<main>`): "Add vault…" and `/` with no
  vault. It writes the entry with `PUT /api/admin/vaults/{id}` (`{ name, path, git, gitInit }`;
  the solo owner and team admins), adds an `index` note to an empty folder, then opens
  `/v/<id>`. Id and default folder (next to the first vault) are `utils/onboarding.ts`. The
  Git remote source clones a GitHub repository (`…/key`, `…/branches`, `…/clone`, ADR-024);
  Settings → Vault's `SettingsVaultGithub` and the shell's `ShellGithubBanner` ("New version
  available", `notify` mode) read `GET /api/vaults/{vault}/git` (`useGithubStatus`). Not in the
  prototype: covered by the app-only `e2e/parity/github.spec.ts`, not a checklist item.
- The vault home's welcome banner (`components/shell/WelcomeBanner.vue`, PRD-044 decision 9):
  the vault's folder from `GET /api/admin/vaults`, Rename (→ Settings → Vault) and Add vault;
  `utils/onboarding.ts` `welcomeFolder` decides (`canAddVault`, dismissed in localStorage
  `fluffmind-welcome-dismissed`, listed entry). App-only `e2e/parity/welcome.spec.ts`
  (`startInstance({ fresh })`: a blank data dir).

## Settings (PRD-044 UI-9)

- `pages/settings.vue` is the layout (section list + one `settings-content` container, max
  `--fm-settings-content-width`); each section is a child page under `pages/settings/`.
  `useSettings()` (`composables/useSettings.ts`) gives the sections this session has (Team:
  team mode, admins or vault owners) and picks the vault Vault shows (current, else last
  visited, else first). Agents is app-wide (card agents-4, PRD-052 § 5): `GET /api/agent/vaults`,
  one "Allow agents on <vault>" switch per owned vault, each on vault's endpoint and tokens in
  `SettingsAgentTokens`; a remote server's vault (`server` set, card agents-10) gets "Allow agents
  on <vault> (<server>)" and its tokens without the MCP endpoint (`remote`). On a desktop its first switch is the agent service (card agents-5,
  `GET|PUT /api/system/agent-service`, hidden on a 404): a switch that hands over (on, or off
  from the service) asks the status every second until the other server answers
  (`utils/settings.ts` `serviceSettled`), then reloads the page so the event streams reconnect;
  its help line is `serviceHelp`. Then "Install the fluffmind command" (card agents-8,
  `GET|POST|DELETE /api/system/cli-path`, hidden on a 404; help line `cliHelp`, refusals
  `cliRefusal`, one shell line per shell shown when the app's PATH lacks the folder, Remove when
  `removable`). It runs its composables before its `await`: vue-i18n and
  `useState` need the setup context. Styles: `assets/css/settings.css`.
- Below 768px (`useMobile()`) the section strip, the Team and Vault tabs (`.settings-tabs` in a
  `.settings-tabbed` section) and each section's primary button are rendered after what they
  follow (DOM order = visual order), not moved with CSS.
- Settings → Vault (PRD-050 B9a, card sync-0) is General · Synchronisation · Modules; the tab is
  in the URL (`/settings/vault?tab=sync`, `?tab=modules`). Synchronisation holds Git snapshots and `SettingsVaultGithub`,
  then the sync targets (`VaultSync`, `SyncTarget`; rights from `utils/sync.ts` `syncRights`: writers
  see status and conflicts, run Sync now and confirm a paused run, owners configure);
  General's Agents block only links to Settings → Agents (Q7a; card agents-4). Browser check: the app-only `e2e/parity/sync.spec.ts`
  (WebDAV and S3 containers of CI job `parity-ui`); user guide `apps/docs/guide/sync.md`. A remote vault has no tabs (`SettingsRemoteVault`).
- Selects whose value matters (roles, access, vault) are native `<select class="settings-select">`.
- Secrets (a new agent token) show once in a `SecretBox`, never in a toast. Invitation links
  are copied only from the dialog that creates them: the binary keeps them hashed.
- Pure helpers (dates, devices, filters, vault pick) are `utils/settings.ts` with tests.
- Modules (ADR-031 § 1): `pages/settings/modules.vue` (the instance switch, admins and the solo
  owner; always in the section list for them, `useSettings`, with the `empty-state` when no module
  is available: owner decision 2026-12-14; read-only with its reason on a `--vault` server and on
  an open instance, whose `/api/admin/vaults` answers 403) and `components/settings/VaultModules.vue` (Settings → Vault's Modules tab, the vault switch for
  its owners, read-only for others, on a `--vault` server and on an open instance, with the reason) list `GET /api/modules` as `SettingsModuleRow`s (DESIGN.md
  `module-row`); a module's strings are `<i18nPrefix>.name` / `.description`. Its settings
  render from its schema with `SettingsSchemaForm` (DESIGN.md `schema-form`): a `secret` is
  write-only, `(set)` + Change, never a value. Types and helpers: `utils/modules.ts` (tests).

## Android app (PRD-055 O11, card android-7)

- `/api/session` says `android` inside the app: offer nothing that cannot work on a phone (Git,
  agents and the CLI, public links, lock and devices), through `useVaults().android`, `lockable`
  (false there) and `utils/platform.ts` (`showsGit`: a remote server's vault keeps its Git;
  `PHONE_HIDDEN_SECTIONS`). A new control of those kinds takes the same gate.
- A message naming "this computer" or Git that a phone shows has a variant under `phone.` at
  the same path (`platform.test.ts`).
- Browser check: `e2e/parity/android-ui.spec.ts` adds the flag to the session's answer.

## Remote servers (PRD-045 RS5)

- A remote server's vault has the id `<server>~<vault>` and `server: { id, name, origin }`,
  `status` in `VaultInfo` (`/api/vaults`); `vaultApi`, `notePath` and the "last vault" take it
  as is. The switcher (`ShellVaultSwitcher`) and the palette's "Switch vault…" group vaults with
  `utils/remotes.ts` `groupVaults` ("This computer", then one group per server with its status).
- Settings → Servers (`pages/settings/servers.vue`) shows where `/api/session` says
  `remotes`. A refused sign-in (`signInError`: 401 `attemptsLeft`, 429 countdown, `reason`) is
  shown in the form: never a reload or the lock page. Removing a server resets a remembered
  vault of it to a local one.
- A relayed call the binary could not make answers `502 { reason, server }` (`remoteFailure`):
  the vault home, a note and the graph show `ShellRemoteUnavailable` (Retry, Sign in again,
  update hint). A remote vault's Vault and Agents settings only link to the server
  (`SettingsRemoteVault`).
- An editor never drops text when its remote server drops (RS6): the autosaves expose `remote`
  (the refused save's `RemoteFailure`), the note and board show `ShellRemoteUnsaved`, and
  `useRemoteRetry` saves again once `GET /api/remotes` says `online` (focus, every 30 s while
  offline, the vault's stream reopening: `reopened` in `useVaultInvalidate`). A write refused for
  that reason says `refusedMessage(error, t)`, never "That did not work". An undo back to the
  saved text clears the refusal. The right pane's editor is left by the split, not a route:
  `openSplit` / `closeSplit` (`useShell`) wait for `leaveRightPane()` (`useLeaveGuard`), which
  asks when that pane holds an unsaved edit; only a deleted note's pane closes without asking.
- Icons named only in a `.ts` file (a section's icon) are not generated by Uno: name them in a
  `.vue` file too.
