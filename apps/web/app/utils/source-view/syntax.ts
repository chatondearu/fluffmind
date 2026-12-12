// DESIGN.md `syntax`: Lezer highlight tags → role → `--fm-*` colour. Shared by the source view's
// theme (`theme.ts`) and the Blocks code-block highlighter (`highlight.ts`), so both colour code
// the same way. Imports @lezer/highlight only: the code-block chunk must not pull CodeMirror's view.
import { Tag, tags as t } from '@lezer/highlight'

/** List and task markers (the grammar tags whole lists as `list`). */
export const listMark = Tag.define()

export type SyntaxRole = 'heading' | 'link' | 'code' | 'quote' | 'lang' | 'key' | 'string' | 'number' | 'keyword' | 'comment' | 'function' | 'type' | 'url' | 'mark' | 'list'

export interface RoleStyle { color: string, fontWeight?: string, fontStyle?: string }

export const ROLE_STYLE: Record<SyntaxRole, RoleStyle> = {
  heading: { color: 'var(--fm-primary)', fontWeight: '600' },
  link: { color: 'var(--fm-link-pressed)' },
  code: { color: 'var(--fm-tag-red-fg)' },
  quote: { color: 'var(--fm-slate)' },
  lang: { color: 'var(--fm-tag-blue-fg)' },
  key: { color: 'var(--fm-tag-orange-fg)' },
  string: { color: 'var(--fm-tag-green-fg)' },
  number: { color: 'var(--fm-tag-orange-fg)' },
  keyword: { color: 'var(--fm-tag-purple-fg)' },
  comment: { color: 'var(--fm-slate)', fontStyle: 'italic' },
  function: { color: 'var(--fm-tag-blue-fg)' },
  type: { color: 'var(--fm-tag-yellow-fg)' },
  url: { color: 'var(--fm-slate)' },
  mark: { color: 'var(--fm-slate)', fontWeight: '400' },
  list: { color: 'var(--fm-primary)' },
}

// Later rules win on the same text: marks after headings and links, so `#` and `[ ]` stay `mark`.
export const SYNTAX_RULES: ReadonlyArray<{ tag: Tag | Tag[], role: SyntaxRole }> = [
  { tag: t.heading, role: 'heading' },
  { tag: t.link, role: 'link' },
  { tag: t.monospace, role: 'code' },
  { tag: t.quote, role: 'quote' },
  { tag: t.labelName, role: 'lang' },
  { tag: [t.propertyName, t.definition(t.propertyName)], role: 'key' },
  { tag: [t.string, t.special(t.string), t.attributeValue], role: 'string' },
  { tag: [t.number, t.bool, t.null, t.atom], role: 'number' },
  { tag: [t.keyword, t.operatorKeyword], role: 'keyword' },
  { tag: t.comment, role: 'comment' },
  { tag: [t.function(t.variableName), t.function(t.propertyName)], role: 'function' },
  { tag: [t.typeName, t.className], role: 'type' },
  { tag: t.url, role: 'url' },
  { tag: [t.processingInstruction, t.contentSeparator, t.meta], role: 'mark' },
  { tag: listMark, role: 'list' },
]
