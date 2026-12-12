# Markdown source view prototype (throwaway)

> **PROTOTYPE — not for merge** unless the owner says so. It answers one question: what
> should the note page's **Markdown** mode (the Rendered | Markdown toggle, `⌘⇧M`) look
> like, now that it is a plain `<textarea>` (`apps/web/app/components/shell/NoteEditor.vue`)?
> Requested by the owner on 2026-12-12: full width, code-editor look (Markdown syntax
> highlighting, line numbers, current line, monospace, soft wrap), still editable.
> Nothing in `apps/web` changes here.

## Open it

Double-click `index.html` (or open `prototypes/markdown-source-view/index.html` in a browser).
Option A loads CodeMirror from `esm.sh`, so it **needs network**; option B and "Today" work
offline. The URL keeps the state, e.g. `index.html?option=compare&dark=1&mobile=0`.

The dashed **Prototype** bar (bottom) is not part of the design:

| Control | What it does |
| ------- | ------------ |
| A · CodeMirror 6 / B · Textarea overlay / A \| B / Today | One option, both side by side (desktop), or today's textarea |
| Dark, Mobile | Theme (DESIGN.md tokens) and a 375px phone frame (also any window under 768px) |
| Wrap, Line numbers | Soft wrap and the gutter, live |
| `option=… · A: line 12/48` | The state, updated on every switch and caret move |

The sample note has frontmatter (with a wikilink value), a heading, inline code, bold,
italic, a wikilink with alias, a callout, a numbered and a task list, an image embed
`![[…]]`, `bash` and `ts` fences, a long line, a horizontal rule, tags and a URL.
Edits are kept in memory only (a switch resets them).

`node prototypes/markdown-source-view/check.cjs` checks that option B's mirror keeps every
line byte for byte (otherwise the caret drifts).

## The two options

| | **A — CodeMirror 6** | **B — textarea + highlighted mirror** |
| --- | --- | --- |
| What | `@codemirror/view` + `lang-markdown` (GFM) + `lang-yaml` frontmatter + `language-data` (each fence's language loaded on demand); wikilinks, embeds, callouts and tags as match decorations | The native `<textarea>` with transparent text over a `<div>` per line drawn by a ~150-line line-based highlighter (`overlay.js`); the gutter and current line are on the mirror rows |
| Bundle (estimate, not measured) | ≈ 120–150 KB gzip at first open of Markdown mode (core ≈ 45, Markdown + the HTML/CSS/JS parsers `lang-markdown` pulls ≈ 60, YAML ≈ 10), + one lazy chunk per fence language. Lazy-loadable: nothing on the Blocks path | ≈ 3 KB gzip, no dependency |
| Highlighting quality | Real parsers: nested Markdown, YAML, 100+ fence languages with proper grammars; incremental, viewport-only (fast on long notes) | Regex per line: right on common Markdown, approximate inside fences (comments, strings, numbers, keywords only), re-renders the whole note per keystroke (fine at a few hundred lines; slow at several thousand) |
| Editing quality | Own undo history, multi-cursor, search (`@codemirror/search`), bracket matching, Tab indent, IME and mobile handled by CM's input layer (mature, but its own: Android GBoard quirks have been reported over the years) | Everything native: IME, undo (the browser's), selection, spellcheck, autocorrect, mobile keyboards behave as today. No search, no indent-on-Tab. Bold/italic must keep glyph widths or the caret drifts; wrapped long lines must wrap identically in both layers (they do in mono) |
| Integration in `apps/web` | New dependency set (pin `@codemirror/*`), a `SourceEditor.vue` wrapper replacing the textarea in `NoteEditor` and `NoteBoard` (v-model, readonly, `⌘⇧M`, save flush), tokens as a CM theme. About 1–2 days with tests | A `SourceEditor.vue` wrapping the same textarea + mirror, the highlighter in `utils/` with unit tests on its line table. About 1 day; edge cases (huge notes, RTL, very long lines) cost more later |
| Risk vs `design-rationale.md` § Editor | The guard forbids a full rich-text/CRDT engine **for `editor-blocks`** (TipTap, ProseMirror). CM6 is a plain-text code editor and would sit only in Markdown mode, outside `editor-blocks`: compatible with the letter, but it is the "generalist editor dependency" the rationale wanted to avoid, so it needs an ADR, lazy loading, and a rule that it never grows into the block editor | None: no dependency, nothing new to justify. The risk is maintenance of our own highlighter |

**Recommendation:** A if Markdown mode is meant to be a real editing surface (search, long
notes, many fence languages); B if it stays an occasional "see/fix the raw file" view.

## Open questions for the owner

Each has a recommendation; nothing is decided.

1. **Which option?** (a) A — CodeMirror 6, lazy-loaded, with an ADR · (b) B — textarea overlay ·
   (c) keep today's textarea, only full width + mono. *Recommended: (a).*
2. **Line numbers on mobile (< 768px)?** (a) hidden · (b) shown, narrower gutter · (c) a setting.
   *Recommended: (a): every column counts at 375px.*
3. **Wrap?** (a) soft wrap always · (b) no wrap, horizontal scroll · (c) soft wrap by default + a
   toggle in the note `⋯` menu. *Recommended: (a); notes are prose.*
4. **Width:** (a) the whole pane, as prototyped · (b) the note width setting
   (`--fm-note-max-width` / the "note width" option) like Rendered mode. *Recommended: (a),
   as the request says.*
5. **Frontmatter folding?** (a) never folded · (b) foldable, open by default · (c) folded by
   default (A only; B cannot fold). *Recommended: (b) if A, else (a).*
6. **Syntax colours:** (a) add `syntax-*` roles to `DESIGN.md` mapped to existing tokens (as
   `styles.css` `--syn-*` does: headings `primary`, links `link`, keys/numbers `tag-orange-fg`,
   strings `tag-green-fg`, …) · (b) a quieter palette (marks and headings only, rest `ink`).
   *Recommended: (a), reviewed in both themes.*
7. **Line numbers in Blocks (Rendered) mode too?** (a) no · (b) yes, as an option.
   *Recommended: (a): blocks are not source lines.*
8. **Board notes** (`NoteBoard` Markdown mode is the same textarea): (a) same source view ·
   (b) leave the board's as is. *Recommended: (a), one component.*
9. **Extras with A** (each optional): search `⌘F` inside the source · `[[` autocomplete as in
   Blocks · click a wikilink with `⌘` to open it. *Recommended: `⌘F` only at first.*
