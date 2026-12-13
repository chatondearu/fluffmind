// DESIGN.md `syntax`: Lezer highlight tags → role. The role → `--fm-*` look is `ROLE_STYLE` of
// `@fluffmind/editor-blocks` (its code blocks use it too); the rules are shared by the source
// view's theme (`theme.ts`) and the Blocks code-block highlighter (`highlight.ts`).
import type { SyntaxRole } from '@fluffmind/editor-blocks/src/code-highlight'
import { Tag, tags as t } from '@lezer/highlight'

// The plain module, not the package entry: this lazy chunk must not pull the editor's components.
export { ROLE_STYLE } from '@fluffmind/editor-blocks/src/code-highlight'

/** List and task markers (the grammar tags whole lists as `list`). */
export const listMark = Tag.define()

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
