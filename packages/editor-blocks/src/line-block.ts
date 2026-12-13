// Live preview (PRD-044 decision 3, UI-5): a "line" block (text, heading, list item, to-do,
// quote) is edited as its whole Markdown line while it has the focus, and the line's prefix
// sets its type. Offsets here are offsets in that raw line.
import { blockPlainText, createEmptyBlock } from './block-text'
import { parseCalloutHead } from './callouts'
import type { PreviewLinks } from './inline-dom'
import { inlinesToMarkdown, parseInlineMarkdown } from './inlines'
import { isListBlock, listIndent } from './list-utils'
import type { EditorMutation } from './list-behavior'
import type { BlockNode, BlockType, InlineNode } from './types'

const LINE_TYPES = new Set<BlockType>(['paragraph', 'heading', 'bulletList', 'orderedList', 'taskList', 'blockquote'])

export function isLineBlock(block: BlockNode): boolean {
  return LINE_TYPES.has(block.type)
}

/** The block's short name, as the prototype and the parity suite say it (`block-<kind>`). */
export function blockKind(block: BlockNode): string {
  switch (block.type) {
    case 'paragraph': return 'p'
    case 'heading': return `h${Math.min(6, Math.max(1, block.level ?? 1))}`
    case 'bulletList': return 'ul'
    case 'orderedList': return 'ol'
    case 'taskList': return 'task'
    case 'blockquote': return 'quote'
    case 'divider': return 'hr'
    default: return block.type
  }
}

/** The inlines a line block shows (a list item keeps them in its one paragraph). */
export function lineInlines(block: BlockNode): InlineNode[] {
  const inlines = isListBlock(block) ? block.children?.[0]?.children?.[0]?.inlines : block.inlines
  return inlines?.length ? inlines : [{ type: 'text', value: '' }]
}

/** A heading holds no tag (card ui-redesign-inline-tags, D1.1): no chips in it. */
export function linePreview(block: BlockNode, preview?: PreviewLinks): PreviewLinks | undefined {
  return preview && block.type === 'heading' ? { ...preview, noTags: true } : preview
}

function withInlines(block: BlockNode, inlines: InlineNode[]): BlockNode {
  if (!isListBlock(block)) return { ...block, inlines }
  const item = block.children![0]!
  const paragraph = item.children![0]!
  return { ...block, children: [{ ...item, children: [{ ...paragraph, inlines }] }] }
}

/** `## `, `- [ ] `, `1. `…: the prefix of a line block's Markdown line. */
export function linePrefix(block: BlockNode, number = 1): string {
  switch (block.type) {
    case 'heading': return `${'#'.repeat(Math.min(6, Math.max(1, block.level ?? 1)))} `
    case 'bulletList': return '- '
    case 'orderedList': return `${number}. `
    case 'taskList': return block.checked ? '- [x] ' : '- [ ] '
    case 'blockquote': return '> '
    default: return ''
  }
}

/** The whole Markdown line of a line block (`number`: an ordered item's place in its list). */
export function blockToLine(block: BlockNode, number = 1): string {
  const text = inlinesToMarkdown(lineInlines(block))
  const prefix = linePrefix(block, number)
  return block.type === 'blockquote' ? prefix + text.split('\n').join('\n> ') : prefix + text
}

/** A block of `type` (and heading `level`) with `inlines`, keeping `prev`'s id and list indent. */
function lineBlock(prev: BlockNode, type: BlockType, inlines: InlineNode[], extra: Partial<BlockNode> = {}): BlockNode {
  const next = withInlines({ ...createEmptyBlock(type, extra.level ?? 1), ...extra }, inlines)
  next.id = prev.id
  if (isListBlock(next)) next.indent = isListBlock(prev) ? listIndent(prev) : 0
  return next
}

/** A line typed in live preview → the block it now is (same id; the prefix sets the type). */
export function lineToBlock(line: string, prev: BlockNode): BlockNode {
  let m: RegExpExecArray | null
  if ((m = /^(#{1,6}) ([\s\S]*)$/.exec(line)))
    return lineBlock(prev, 'heading', parseInlineMarkdown(m[2]!), { level: m[1]!.length })
  if ((m = /^[-*+] \[([ xX])\] ([\s\S]*)$/.exec(line)))
    return lineBlock(prev, 'taskList', parseInlineMarkdown(m[2]!), { checked: m[1] !== ' ' })
  if ((m = /^[-*+] ([\s\S]*)$/.exec(line)))
    return lineBlock(prev, 'bulletList', parseInlineMarkdown(m[1]!))
  if ((m = /^\d+[.)] ([\s\S]*)$/.exec(line)))
    return lineBlock(prev, 'orderedList', parseInlineMarkdown(m[1]!))
  if ((m = /^> ?([\s\S]*)$/.exec(line)))
    return lineBlock(prev, 'blockquote', parseInlineMarkdown(m[1]!.replace(/\n> ?/g, '\n')))
  return lineBlock(prev, 'paragraph', parseInlineMarkdown(line))
}

/**
 * Whether "Turn into" keeps the block's content: a callout or quote holding anything but
 * paragraphs (a list, code, a table…) has no one-text form, so it cannot be turned into.
 */
export function canConvert(block: BlockNode): boolean {
  // A chip has no text to keep: its menu is "Delete file" and "Delete block" (PRD-048 § 6).
  if (block.type === 'file') return false
  return block.type !== 'callout' || (block.children ?? []).every(child => child.type === 'paragraph')
}

/** A callout of paragraphs as one text: its title, then its lines, their Markdown kept. */
function calloutInlines(block: BlockNode): InlineNode[] {
  const lines = [block.text ?? '', ...(block.children ?? []).map(child => inlinesToMarkdown(child.inlines ?? []))]
  return parseInlineMarkdown(lines.filter(Boolean).join('\n'))
}

/**
 * "Turn into" and the slash menu: the same text (and id) as another type; a divider drops
 * the text. A block that is not a line block keeps its plain text (a callout, its Markdown).
 * A block that `canConvert` refuses is returned unchanged.
 */
export function convertBlock(block: BlockNode, type: BlockType, level = 1): BlockNode {
  if (!canConvert(block) || (type === 'callout' && block.type === 'callout')) return block
  if (type === 'divider') return { id: block.id, type: 'divider' }
  const inlines = isLineBlock(block)
    ? lineInlines(block)
    : block.type === 'callout' ? calloutInlines(block) : parseInlineMarkdown(blockPlainText(block))
  if (type === 'callout') {
    // The text goes in the callout's first line.
    const callout = createEmptyBlock('callout')
    return { ...callout, id: block.id, children: [withInlines(callout.children![0]!, inlines)] }
  }
  const next = withInlines(createEmptyBlock(type, level), inlines)
  next.id = block.id
  if (type === 'taskList') next.checked = false
  return next
}

/** A one-line quote `> [!type]fold Title` → that callout (same id), with an empty first line. */
export function quoteToCallout(block: BlockNode): BlockNode | null {
  const head = block.type === 'blockquote' ? parseCalloutHead(inlinesToMarkdown(lineInlines(block))) : null
  return head && { ...createEmptyBlock('callout'), id: block.id, calloutKind: head.kind, fold: head.fold, text: head.title }
}

/**
 * Enter in live preview at `offset` of the raw `line`: a callout header (`> [!note] Title`)
 * becomes that callout, the caret in its first line; the text before stays, the text after
 * goes to a new block (a list continues with an item of its type). Enter on an empty list
 * item outdents it, or turns it into text at the top level.
 */
export function splitLine(blocks: BlockNode[], index: number, line: string, offset: number): EditorMutation {
  const block = blocks[index]!
  const before = lineToBlock(line.slice(0, offset), block)
  const after = line.slice(offset)
  const copy = [...blocks]
  const callout = after ? null : quoteToCallout(before)
  if (callout) {
    copy[index] = callout
    return { blocks: copy, focusIndex: index, focusOffset: 0 }
  }
  if (isListBlock(before) && !blockPlainText(before) && !after) {
    copy[index] = listIndent(before) > 0
      ? { ...before, indent: listIndent(before) - 1 }
      : { id: block.id, type: 'paragraph', inlines: [{ type: 'text', value: '' }] }
    return { blocks: copy, focusIndex: index, focusOffset: 0 }
  }
  const fresh = createEmptyBlock(isListBlock(before) ? before.type : 'paragraph')
  const prefix = isListBlock(before) ? linePrefix(fresh) : ''
  const next = lineToBlock(prefix + after, isListBlock(before) ? { ...fresh, indent: listIndent(before) } : fresh)
  copy[index] = before
  copy.splice(index + 1, 0, next)
  return { blocks: copy, focusIndex: index + 1, focusOffset: prefix.length }
}

/** ⌘B / ⌘I / ⌘E on the raw line: wraps `[from, to)` in `marker`, or unwraps it. */
export function toggleWrap(line: string, from: number, to: number, marker: string): { line: string, from: number, to: number } {
  const n = marker.length
  if (line.slice(from - n, from) === marker && line.slice(to, to + n) === marker)
    return { line: line.slice(0, from - n) + line.slice(from, to) + line.slice(to + n), from: from - n, to: to - n }
  return { line: line.slice(0, from) + marker + line.slice(from, to) + marker + line.slice(to), from: from + n, to: to + n }
}

/**
 * The `[[` just typed at `at` becomes `link`, the Markdown the picker answered (`[[target]]`, or a
 * Markdown link to a file whose name a wikilink cannot hold); the caret goes after it.
 */
export function insertLink(line: string, at: number, link: string): { line: string, caret: number } {
  return { line: line.slice(0, at) + link + line.slice(at + 2), caret: at + link.length }
}
