---
title: "feat(web): `⌘`-click a wikilink in the Markdown source view opens it"
status: in-review
priority: P2
updated: 2026-12-13
blocked_by: []
---

Deferred by the owner (decision 9a, 2026-12-12): [[markdown-source-view]] (shipped, #279, #287)
shipped `⌘F` only. Linked from [[epic-ui-redesign]] § Deferred work. Decision record:
[[../decisions/ADR-030-codemirror-markdown-source-view|ADR-030]] (an extension is its own card) ·
PRD [[../../prd/PRD-044-ui-redesign|PRD-044]] decision 9. Size S. Release: 2.0.0-beta.7.

## Today

- Rendered mode (`NotePane.vue` `onClick`, capture phase, on `a[data-wikilink]`): plain click opens
  in the current tab, `⌘`/`Ctrl` in a new tab, `Alt` (or any click in the right pane) on the right
  (`useShell`); an unresolved link is created at once for a writer, nothing for a reader. Attachment
  embeds follow their own `href` (`target=_blank`).
- Source view (`utils/source-view/index.ts`, `matchers.ts`, `SourceEditor.vue`): wikilinks get a
  class only (no target attribute, no resolved state), no click handling. `NoteBoard.vue` uses the
  same `SourceEditor`.

## Decisions (owner, 2026-12-13)

- **B1.1 (a)** A plain click places the caret. `⌘`/`Ctrl`-click opens in place, `⌘⇧`/`Ctrl⇧`-click
  in a new tab, `Alt`-click in the right pane.
- **B1.2 (a)** Keyboard: `⌘Enter` / `Ctrl+Enter` opens the link under the caret, with the same
  extra modifiers (`⇧` new tab, `Alt` right pane).
- **B1.3 (a)** An unresolved link is created as in Rendered mode (writer only).
- **B1.4 (a)** Wikilinks and `![[embeds]]` only (an attachment opens as in Rendered mode); relative
  Markdown links `[x](a.md)` are out of scope.
- **B.1 (a)** Boards' Markdown mode too.

## Acceptance

- [x] Each modifier opens the target as decided, in notes and boards; a plain click only moves the
      caret; `⌘Enter` variants work on the link under the caret.
- [x] Resolution through the app's `resolveWikilink` (same as Rendered); unresolved → created for a
      writer, nothing for a reader.
- [x] Unit tests (`source-editor.test.ts` / `matchers.test.ts`) and `e2e/parity/source-view.spec.ts`
      on the `app` target; shortcuts listed where the app lists keyboard shortcuts (if any) and in
      the user guide; i18n EN + FR for any new string; `pnpm lint`, `typecheck`, `test` green.

## Shipped

`NotePane` provides its link opener (`openSourceLink`, the Rendered click's logic, plus a vault
file opened in a new tab); `SourceEditor` injects it; `utils/source-view/index.ts` `linkOpening`
(mousedown on a `.cm-wikilink` / `.cm-embed` mark, `Mod-Enter` / `Mod-Shift-Enter` /
`Mod-Alt-Enter`, which fall back to a new line off a link) and `matchers.ts` `linkAt`. No new
string (the app has no shortcut list); user guide `apps/docs/guide/getting-started.md` § Markdown
mode. Not done: a pointer cursor while a modifier is held (optional), touch (no modifiers).

## Overlaps

`utils/source-view/index.ts`, `SourceEditor.vue` with [[markdown-source-wikilink-autocomplete]]
(run one, then the other); `NotePane.vue` click handler with [[media-6-split-pane-files]].
