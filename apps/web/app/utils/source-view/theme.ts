// The source view's look (ADR-030 § 5, DESIGN.md `source-view` and `syntax`): `--fm-*` variables
// only, so light and dark follow the app theme.
import { HighlightStyle } from '@codemirror/language'
import { EditorView } from '@codemirror/view'
import { Tag, tags as t } from '@lezer/highlight'

/** List and task markers (the grammar tags whole lists as `list`). */
export const listMark = Tag.define()

// Later rules win on the same text: marks after headings and links, so `#` and `[ ]` stay `mark`.
export const highlightStyle = HighlightStyle.define([
  { tag: t.heading, color: 'var(--fm-primary)', fontWeight: '600' },
  { tag: t.emphasis, fontStyle: 'italic' },
  { tag: t.strong, fontWeight: '600' },
  { tag: t.strikethrough, textDecoration: 'line-through' },
  { tag: t.link, color: 'var(--fm-link-pressed)' },
  { tag: t.monospace, color: 'var(--fm-tag-red-fg)' },
  { tag: t.quote, color: 'var(--fm-slate)' },
  { tag: t.labelName, color: 'var(--fm-tag-blue-fg)' },
  { tag: [t.propertyName, t.definition(t.propertyName)], color: 'var(--fm-tag-orange-fg)' },
  { tag: [t.string, t.special(t.string), t.attributeValue], color: 'var(--fm-tag-green-fg)' },
  { tag: [t.number, t.bool, t.null, t.atom], color: 'var(--fm-tag-orange-fg)' },
  { tag: [t.keyword, t.operatorKeyword], color: 'var(--fm-tag-purple-fg)' },
  { tag: t.comment, color: 'var(--fm-slate)', fontStyle: 'italic' },
  { tag: [t.function(t.variableName), t.function(t.propertyName)], color: 'var(--fm-tag-blue-fg)' },
  { tag: [t.typeName, t.className], color: 'var(--fm-tag-yellow-fg)' },
  { tag: t.url, color: 'var(--fm-slate)' },
  { tag: [t.processingInstruction, t.contentSeparator, t.meta], color: 'var(--fm-slate)', fontWeight: '400' },
  { tag: listMark, color: 'var(--fm-primary)' },
])

const focusRing = { outline: 'var(--fm-focus-width) solid var(--fm-primary)', outlineOffset: 'var(--fm-focus-width)' }

export const sourceTheme = EditorView.theme({
  '&': { color: 'var(--fm-charcoal)', backgroundColor: 'var(--fm-canvas)', fontSize: 'var(--fm-text-ui)' },
  '&.cm-focused': { outline: 'none' },
  '.cm-scroller': { fontFamily: 'var(--fm-font-mono)', lineHeight: '1.6' },
  // The view fills the pane: at least the visible height, then it grows with the text.
  '.cm-content, .cm-gutter': { minHeight: '60vh' },
  '.cm-content': { caretColor: 'var(--fm-ink)', padding: 'var(--fm-space-xs) 0' },
  '.cm-line': { padding: '0 var(--fm-space-xs)' },
  '.cm-cursor, .cm-dropCursor': { borderLeftColor: 'var(--fm-ink)' },
  '.cm-gutters': { backgroundColor: 'var(--fm-canvas)', color: 'var(--fm-slate)', border: 'none' },
  '.cm-lineNumbers .cm-gutterElement': { padding: '0 var(--fm-space-xs)', minWidth: '3ch' },
  '.cm-activeLine, .cm-activeLineGutter': { backgroundColor: 'transparent' },
  '.cm-activeLineGutter': { color: 'var(--fm-ink)' },
  '&.cm-focused .cm-activeLine, &.cm-focused .cm-activeLineGutter': { backgroundColor: 'var(--fm-surface)' },
  '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection': {
    background: 'var(--fm-primary-container)',
  },
  '.cm-fence': { backgroundColor: 'var(--fm-surface)' },
  '.cm-wikilink, .cm-wikilink *': { color: 'var(--fm-link-pressed)' },
  // After `.cm-wikilink`: the `[[` `]]` brackets are `mark` (DESIGN.md `syntax`).
  '.cm-wikilink-bracket, .cm-wikilink-bracket *': { color: 'var(--fm-slate)' },
  '.cm-embed, .cm-embed *': { color: 'var(--fm-tag-purple-fg)' },
  '.cm-callout, .cm-callout *': { color: 'var(--fm-warning)', fontWeight: '600' },
  '.cm-tag, .cm-tag *': { color: 'var(--fm-tag-pink-fg)' },
  // The frontmatter fold: a chevron, and `…` in a `surface` chip when folded.
  '.cm-fold-gutter .cm-gutterElement': { display: 'flex', alignItems: 'center', padding: '0 var(--fm-space-xxs)', cursor: 'pointer' },
  '.cm-fold-button, .cm-fold-inline': { padding: '0', border: 'none', backgroundColor: 'transparent', font: 'inherit' },
  '.cm-fold-button': { display: 'flex', cursor: 'pointer' },
  '.cm-fold-marker': { display: 'block', width: '1rem', height: '1rem', color: 'var(--fm-slate)' },
  '.cm-fold-inline:focus-visible': focusRing,
  '.cm-fold-inline': {
    display: 'inline-flex',
    alignItems: 'center',
    justifyContent: 'center',
    width: '2.75rem',
    height: '2.75rem',
    verticalAlign: 'middle',
    cursor: 'pointer',
  },
  '.cm-foldPlaceholder': {
    margin: '0 var(--fm-space-xxs)',
    padding: '0 var(--fm-space-xxs)',
    border: 'none',
    borderRadius: 'var(--fm-radius-xs)',
    backgroundColor: 'var(--fm-surface)',
    color: 'var(--fm-slate)',
  },
  // Search: matches `primary-container`, the current one with a `primary` outline.
  '.cm-searchMatch': { backgroundColor: 'var(--fm-primary-container)' },
  '.cm-searchMatch.cm-searchMatch-selected': { backgroundColor: 'var(--fm-primary-container)', outline: '0.125rem solid var(--fm-primary)' },
  '.cm-panels': { backgroundColor: 'var(--fm-canvas)', color: 'var(--fm-charcoal)' },
  '.cm-panels.cm-panels-top': { borderBottom: '0.0625rem solid var(--fm-hairline)' },
  '.cm-panels.cm-panels-bottom': { borderTop: '0.0625rem solid var(--fm-hairline)' },
  '.cm-search-panel': { display: 'flex', alignItems: 'center', gap: 'var(--fm-space-xxs)', padding: 'var(--fm-space-xs)' },
  '.cm-search-input': {
    flex: '1 1 auto',
    minWidth: '0',
    maxWidth: '20rem',
    height: '1.75rem',
    padding: '0 var(--fm-space-xs)',
    border: '0.0625rem solid var(--fm-border-input)',
    borderRadius: 'var(--fm-radius-sm)',
    backgroundColor: 'var(--fm-canvas)',
    color: 'var(--fm-ink)',
    fontFamily: 'var(--fm-font-sans)',
    fontSize: 'var(--fm-text-ui)',
  },
  '.cm-search-input::placeholder': { color: 'var(--fm-placeholder)' },
  '.cm-search-input:focus-visible': focusRing,
  '.cm-search-button': {
    display: 'inline-flex',
    alignItems: 'center',
    justifyContent: 'center',
    width: '1.75rem',
    height: '1.75rem',
    padding: '0',
    border: 'none',
    borderRadius: 'var(--fm-radius-sm)',
    backgroundColor: 'transparent',
    color: 'var(--fm-slate)',
    cursor: 'pointer',
  },
  '.cm-search-button:hover': { backgroundColor: 'var(--fm-surface-high)', color: 'var(--fm-ink)' },
  '.cm-search-button:focus-visible': focusRing,
})

/** Below 768px: `md` side padding, 44px search controls. */
export const mobileTheme = EditorView.theme({
  '.cm-line': { padding: '0 var(--fm-space-md)' },
  '.cm-search-input': { height: '2.75rem', maxWidth: 'none' },
  '.cm-search-button': { width: '2.75rem', height: '2.75rem' },
})
