# ADR-030 — CodeMirror 6 for the Markdown source view only (lazy chunk, never in editor-blocks)

- **Status**: accepted (owner decisions 1a–9a, 2026-12-12, on the prototype of PR #270; code blocks in Blocks mode: owner 1c, 2b, 2026-12-12); amended 2026-12-18 for the HTML page editor (see Amendment)
- **Date**: 2026-12-12
- **Tags**: #editor #frontend #dependencies
- **Board**: [[../board/markdown-source-view|markdown-source-view]], [[../board/code-block-highlighting|code-block-highlighting]] · Prototype: `prototypes/markdown-source-view/` (draft PR #270, not merged)
- **Supersedes**: nothing
- **Unaffected**: [[ADR-008-inline-rich-contenteditable|ADR-008]] (the block editor stays contenteditable + markdown-as-you-type), [[ADR-022-static-design-tokens|ADR-022]] (the theme reads the same tokens)

## Context

The note page's Markdown mode (Rendered | Markdown, `⌘⇧M`) and a board's Markdown mode show the
whole file in a plain `<textarea class="md-source">` (`apps/web/app/components/shell/NoteEditor.vue`,
`NoteBoard.vue`). The owner (2026-12-12) wants it to fill the pane and read like a code editor:
Markdown highlighting (headings, emphasis, links, `[[wikilinks]]`, `![[embeds]]`, YAML frontmatter,
fences with their language, lists, quotes, callouts), line numbers, current line, monospace, soft
wrap, still editable.

The prototype compared (A) CodeMirror 6 with (B) a textarea over a regex-highlighted mirror. B has
no dependency but approximate fences, a full re-render per keystroke and no search; A has real
parsers (GFM, YAML, fence languages loaded on demand), incremental viewport rendering, search and
folding, at about 120–150 KB gzip.

`foam/product/design-rationale.md` § Editor builds `packages/editor-blocks` from scratch "to avoid
inheriting a generalist editor's compatibility risk" and forbids a full ProseMirror-style rich-text
engine there. CodeMirror 6 is a plain-text code editor, not a rich-text engine, and would sit
outside `editor-blocks`; it is still the kind of generalist editor dependency that guard is wary of,
so its use is bounded here.

## Decision

1. **Scope.** CodeMirror 6 (`@codemirror/*` and the `@lezer/*` packages they pull) is used for **the
   Markdown source view only**: the Markdown mode of notes and of boards, one component
   (`apps/web/app/components/shell/SourceEditor.vue`, owner 8a). It is **never** imported by
   `packages/editor-blocks`, never used for Rendered / Blocks mode, and never grows into a rich-text
   or block editor. An ESLint `no-restricted-imports` rule (patterns `@codemirror/*`, `@lezer/*`)
   enforces it in **both** configs, since the root one ignores `apps/**` and `apps/web` lints only
   itself: the root `eslint.config.mjs` bans them in every package (files `packages/**/*.ts` and
   `packages/editor-blocks/src/**/*.vue`, the `.vue` files it parses as JavaScript), and
   `apps/web/eslint.config.mjs` bans them in `app/**/*.{ts,vue}` except
   `app/components/shell/SourceEditor.vue`, `app/components/shell/HtmlEditor.vue` (the amendment
   below) and `app/utils/source-view/**`, the only places allowed to import them.
   **Optional extension: code blocks in `editor-blocks`** (owner addition and decisions 1c, 2b,
   2026-12-12). A fenced code block in Blocks mode may be **displayed** with the same highlighter,
   **highlight only**: an unfocused code block shows its text highlighted (and line numbers from 2
   lines up, hidden below 768px); the focused block is edited in today's plain editing surface
   without highlighting. `editor-blocks` still imports no `@codemirror/*` / `@lezer/*`: the app
   hands `BlockEditor` an optional host function (like the `files` host) that returns highlighted
   tokens from `utils/source-view/`, and the block renders them as DOM text (never HTML); without
   the host, or before it answers, the block looks as today. The block model, parsing and
   serialising stay unchanged. Card [[../board/code-block-highlighting|code-block-highlighting]].
   A real CodeMirror editor inside a code block is a later card
   ([[../board/code-block-editor|code-block-editor]]) and needs an amendment of this ADR first.
2. **Lazy chunk.** The CodeMirror code is a dynamic `import()` made when a Markdown view first
   mounts; nothing of it is in the entry bundle, and a Blocks page loads none of it unless it shows
   a fenced code block (the extension of § 1: then the highlighter only, no `@codemirror/view`).
   Each fence language
   (`@codemirror/language-data`) is its own lazy chunk, loaded when a fence names it. Until the chunk
   is ready, and if it fails to load, the view is today's `<textarea>` with the same text (no edit
   lost, no blank pane).
3. **Pinned versions.** Every `@codemirror/*` and `@lezer/*` dependency in `apps/web/package.json`
   is an exact version (no `^` / `~`); a bump is its own PR that re-runs the source-view tests and
   re-measures the budget.
4. **Bundle budget.** The chunk(s) loaded at the first open of a Markdown view, fence languages
   excluded, stay **≤ 150 KB gzip**; the entry bundle grows by **≤ 2 KB gzip** (the async wrapper).
   The implementing card records the measured sizes in its PR; a later change over budget needs the
   owner's OK.
5. **Theme from tokens.** The editor theme (`EditorView.theme` + a `HighlightStyle`) uses only
   `--fm-*` CSS variables: the `syntax-*` roles and the `source-view` component of `DESIGN.md`
   (owner 6a), so light and dark follow the app theme with no second palette. No raw colour or `px`
   in the theme (the token lint rule applies).
6. **Behaviour (owner 2a–5b, 7a, 9a).** Soft wrap always; the view takes the whole pane, not the
   note width setting; line numbers shown at ≥ 768px and hidden below; the frontmatter block is
   foldable and open by default; no line numbers in Blocks mode, except fenced code blocks (owner
   2b, § 1); `⌘F` / `Ctrl+F` searches inside
   the source (`@codemirror/search`). `[[` autocomplete and `⌘`-click on a wikilink are later cards.

## Amendment — the HTML page editor (2026-12-18, card [[../board/html-pages-edit|html-pages-edit]], [[ADR-033-html-pages-sandbox|ADR-033]] H7b)

CodeMirror 6 is no longer "the Markdown source view only": it is also the **source editor of a vault
HTML page**, for a writer. Everything above stays, with these changes:

- **One more component.** `app/components/shell/HtmlEditor.vue` (with `app/utils/source-view/html.ts`)
  joins `SourceEditor.vue` in the ESLint exception list of `apps/web`. The root config still bans
  CodeMirror in every package; `packages/editor-blocks` still imports none.
- **Own lazy chunk.** `utils/source-view/html.ts` is a dynamic `import()` made when a writer first
  switches a page to Edit (`@codemirror/lang-html`, pinned, with the CSS and JavaScript languages it
  embeds). A reader, and a writer who only views, load none of it, and the Markdown chunk (§ 4's
  budget) does not grow. A failed load shows a message, never a textarea: a textarea would
  normalise the page's line endings and break the byte round trip.
- **Bytes in, bytes out.** The editor keeps the file's own line ending (`EditorState.lineSeparator`;
  text read with `sliceDoc`), reads UTF-8 only, and leaves the byte order mark to the server. A file
  that mixes line endings, or is not UTF-8, stays viewable but is not edited (maintainer,
  2026-12-18).
- **Explicit save.** Save and ⌘/Ctrl+S, an unsaved-text guard (`useLeaveGuard`, `onWindowClose`), no
  autosave (maintainer, 2026-12-18): a half-typed `<script>` is never written behind the writer's back.
  `PUT /api/pages/{*path}` carries the `ETag` it read, so a change made elsewhere is a 409.
- **Same exit plan.** `HtmlEditor.vue` is the seam; no other file imports CodeMirror, and nothing of
  CodeMirror is persisted. The Markdown parser, frontmatter and wikilink rewrite know nothing of HTML
  mode.

## Exit plan

`SourceEditor.vue` is the only seam: `v-model` (the file text), `readonly` and an accessible label,
the same contract as today's textarea. Replacing CodeMirror (it stalls, breaks on a mobile
keyboard we must support, or outgrows the budget) means replacing that one component, for example by
the prototype's option B (`prototypes/markdown-source-view/overlay.js`: textarea + highlighted
mirror) or by the plain textarea it already falls back to. No other file imports CodeMirror (§ 1),
the file format is untouched, and no CodeMirror state is persisted.

## Alternatives considered

| Alternative | Why rejected |
| ----------- | ------------ |
| B — textarea + regex-highlighted mirror | Owner chose A (1a): approximate fences, full re-render per keystroke, no search or folding; kept as the exit path. |
| Keep the textarea, full width + mono only | Does not meet the request (highlighting, line numbers, current line). |
| Monaco | Several MB, built for an IDE; far past the budget. |
| CodeMirror imported by `editor-blocks` (an editor per code block, live preview) | The block editor stays ADR-008's contenteditable; code blocks get highlight only, through a host function (§ 1, owner 1c). A per-block editor is deferred ([[../board/code-block-editor|code-block-editor]]). |
| Load CodeMirror eagerly | Every note open would pay for a mode most visits never use. |

## Consequences

- **Positive**: a real source editor (correct highlighting for nested Markdown, YAML and fence
  languages, search, folding, fast on long notes) for notes and boards through one component.
- **Negative**: a new dependency family to keep pinned and bumped; CodeMirror's own input layer
  replaces the browser's in Markdown mode (IME and mobile keyboards are its code, not ours); the
  theme is one more consumer of the tokens to review in both themes.
- **Constraint**: no `@codemirror/*` / `@lezer/*` import outside `SourceEditor.vue`,
  `HtmlEditor.vue` and `utils/source-view/` (lint rule); exact versions; the budget of § 4; theme colours only from
  `DESIGN.md` `syntax-*` roles; any extension beyond § 6 (autocomplete, `⌘`-click, vim keys…) is its
  own card checked against § 1.

## References

- `foam/product/design-rationale.md` § Editor; [[ADR-008-inline-rich-contenteditable|ADR-008]]
- `prototypes/markdown-source-view/README.md` (PR #270): options, estimates, the 9 questions
- `apps/web/app/components/shell/NoteEditor.vue`, `NoteBoard.vue` (`.md-source` textarea),
  `composables/useNoteView.ts` (`⌘⇧M`), `composables/useNoteAutosave.ts`, `useBoardAutosave.ts`
- `DESIGN.md` § Colour roles (`syntax-*`), § Components (`source-view`)
