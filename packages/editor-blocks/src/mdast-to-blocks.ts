import type {
  Blockquote,
  Content,
  Image,
  List,
  ListItem,
  Node,
  Paragraph,
  PhrasingContent,
  Root,
  TableCell,
} from 'mdast'

import { blocksToMarkdown } from './blocks-to-markdown'
import { parseCalloutHead } from './callouts'
import { attachmentLinkTarget, embedSize, isAttachmentTarget } from './files'
import { createBlockId } from './ids'
import { inlinesToPlainText } from './inlines'
import type { BlockNode, InlineNode, TableRow } from './types'
import { expandTextWithWikilinks } from './wikilinks'

function block(partial: Omit<BlockNode, 'id'> & { id?: string }): BlockNode {
  return { id: partial.id ?? createBlockId(), ...partial }
}

/**
 * Convert a remark mdast root into block nodes (#57). `source` is the Markdown `ast` was
 * parsed from: a node the editor does not model keeps its exact text.
 */
export function mdastToBlocks(ast: Root, source: string): BlockNode[] {
  return ast.children.flatMap(node => blockFromTopLevel(node, source))
}

/** A node's text in `source`. */
export function sourceOf(node: Node, source: string): string {
  return source.slice(node.position?.start.offset ?? 0, node.position?.end.offset ?? 0)
}

/** The blocks of a node's source slice `[start, end)`, read together. */
export interface SourcePart { blocks: BlockNode[], start: number, end: number }

/**
 * Sibling nodes' blocks, each with the node it came from (`BlockSource`): a save writes an
 * unchanged node as its slice of `doc` (`serializeDocument`). `end`: where the siblings' parent
 * ends; `parent`: the start of their quote (none at the top level).
 */
export function withSources(parts: SourcePart[], doc: string, end: number, parent?: number): BlockNode[] {
  const tail = doc.slice(parts.at(-1)?.end ?? end, end)
  return parts.flatMap(({ blocks, start, end }, index) => {
    const source = { doc, index, parent, parts: blocks.length, start, end, markdown: blocksToMarkdown(blocks), tail }
    return blocks.map((block, part) => ({ ...block, source: { ...source, part, type: block.type } }))
  })
}

function partOf(node: Content, source: string, depth: number): SourcePart {
  const start = node.position?.start.offset ?? 0
  // A node in a quote (a list) may end with the quote's blank lines (only its `depth` markers):
  // they go between nodes. A line with more (`>     >` in indented code) is the node's.
  const blank = new RegExp(`(?:\\r?\\n(?:[ \\t]*>){0,${depth}}[ \\t]*)+$`)
  const end = start + source.slice(start, node.position?.end.offset ?? 0).replace(blank, '').length
  return { blocks: blockFromTopLevel(node, source, depth), start, end }
}

/** `raw` less the `>` markers of the `depth` quotes it is in, on each line after its first. */
function unquote(raw: string, depth: number): string {
  return depth ? raw.replace(new RegExp(`(\\r?\\n)(?:[ \\t]*>[ \\t]?){0,${depth}}`, 'g'), '$1') : raw
}

/** `depth`: how many quotes the node is in (its source lines start with their `>` markers). */
export function blockFromTopLevel(node: Content, source: string, depth = 0): BlockNode[] {
  switch (node.type) {
    case 'paragraph':
      return paragraphToBlocks(node, source, depth)
    case 'heading':
      return [block({
        type: 'heading',
        level: node.depth,
        inlines: phrasingToInlines(node.children, source, depth),
      })]
    case 'list':
      // Its items are flattened into blocks: a quote in an item would come out of the list
      // when the list is written anew, so such a list stays whole and read-only.
      if (hasQuote(node)) return [block({ type: 'fallback', raw: unquote(sourceOf(node, source), depth) })]
      return flattenList(node, 0, source, depth)
    case 'code':
      if ((node.lang ?? '').toLowerCase() === 'mermaid') {
        return [block({
          type: 'mermaid',
          text: node.value.replace(/\n$/, ''),
        })]
      }
      return [block({
        type: 'code',
        lang: node.lang ?? null,
        text: node.value.replace(/\n$/, ''),
      })]
    case 'table':
      return [block({
        type: 'table',
        rows: tableToRows(node, source, depth),
      })]
    case 'blockquote':
      return blockquoteToBlocks(node, source, depth + 1)
    case 'thematicBreak':
      return [block({ type: 'divider' })]
    case 'image':
      return [imageToBlock(node)]
    default:
      // HTML, definitions, footnotes…: shown read-only, written back as they were.
      return [block({ type: 'fallback', raw: unquote(sourceOf(node, source), depth) })]
  }
}

/** `text`: the paragraph's source, for one rebuilt without positions (a callout's first line). */
function paragraphToBlocks(node: Paragraph, source: string, depth = 0, text = sourceOf(node, source)): BlockNode[] {
  const children = node.children
  if (children.length === 1 && children[0]!.type === 'image') {
    return [imageToBlock(children[0])]
  }
  // An Obsidian embed of a file alone on its line (ADR-026 § 2): the same image block, written
  // back as is. A note transclusion (`![[Meeting notes]]`) stays text with its wikilink.
  const embed = OBSIDIAN_EMBED.exec(sourceOf(node, source).trim())
  if (embed && isAttachmentTarget(embed[1]!)) {
    const parts = embed[2]?.split('|') ?? []
    const size = parts.length && embedSize(parts.at(-1)).width ? parts.pop() : undefined
    return [block({ type: 'image', embed: true, url: embed[1]!, alt: parts.join('|'), title: '', ...(size ? { size } : {}) })]
  }
  const chip = fileLinkToBlock(node, source, depth, text.trim())
  if (chip) return [chip]
  return [block({ type: 'paragraph', inlines: phrasingToInlines(children, source, depth) })]
}

/** `![[target]]` or `![[target|alt]]`. */
const OBSIDIAN_EMBED = /^!\[\[([^[\]|\n]+)(?:\|([^[\]\n]*))?\]\]$/
/** `[[target]]` or `[[target|text]]`. */
const WIKILINK = /^\[\[([^[\]|\n]+)(?:\|([^[\]\n]*))?\]\]$/

/**
 * A paragraph that is only a link to a vault file, `[text](path)` or `[[target]]` /
 * `[[target|text]]` with an attachment extension, on one line: an attachment chip (ADR-029
 * § 6), written back as it was read. A link inside a sentence stays an inline link.
 */
function fileLinkToBlock(node: Paragraph, source: string, depth: number, text: string): BlockNode | null {
  const only = node.children.length === 1 ? node.children[0]! : null
  if (only?.type === 'link') {
    const raw = sourceOf(only, source)
    // A linked picture (`[![cover](a.png)](doc.pdf)`) keeps its picture.
    if (!raw || raw.includes('\n') || only.children.some(child => child.type === 'image') || !attachmentLinkTarget(only.url, true)) return null
    return block({ type: 'file', url: only.url, alt: inlinesToPlainText(phrasingToInlines(only.children, source, depth)), raw })
  }
  // The paragraph's source, not its nodes: remark splits `[[a|The *spec*]]` into several, and an
  // escape (`\_`) is written back as it was.
  const wikilink = WIKILINK.exec(text)
  if (!wikilink || !isAttachmentTarget(wikilink[1]!)) return null
  return block({ type: 'file', embed: true, url: wikilink[1]!, alt: wikilink[2] ?? '', raw: text })
}

function imageToBlock(node: Image): BlockNode {
  return block({
    type: 'image',
    url: node.url,
    alt: node.alt ?? '',
    title: node.title ?? '',
  })
}

/**
 * A quote of paragraphs only is a quote line; a callout, or a quote holding other blocks, is a
 * `callout` block whose children are its blocks. `depth`: this quote's level (1 at the top).
 */
function blockquoteToBlocks(node: Blockquote, source: string, depth: number): BlockNode[] {
  const callout = calloutToBlock(node, source, depth)
  if (callout) return [callout]
  if (node.children.some(child => child.type !== 'paragraph')) {
    const parts = node.children.map(child => partOf(child, source, depth))
    return [block({ type: 'callout', children: withSources(parts, source, node.position?.end.offset ?? 0, node.position?.start.offset ?? 0) })]
  }
  const inlines: InlineNode[] = []
  for (const paragraph of node.children as Paragraph[]) {
    if (inlines.length > 0) {
      inlines.push({ type: 'text', value: '\n' })
    }
    inlines.push(...phrasingToInlines(paragraph.children, source, depth))
  }
  return [block({ type: 'blockquote', inlines: inlines.length ? inlines : [{ type: 'text', value: '' }] })]
}

/**
 * A quote whose first line is `[!kind]fold title`. The rest of its first paragraph, after
 * that line, is its first child; null when the header line ends inside a mark (`**a\nb**`).
 */
function calloutToBlock(node: Blockquote, source: string, depth: number): BlockNode | null {
  const first = node.children[0]
  if (first?.type !== 'paragraph') return null
  const start = first.position?.start.offset ?? 0
  const end = first.position?.end.offset ?? 0
  if (source.slice(node.position?.start.offset ?? 0, start).includes('\n')) return null
  const newline = source.indexOf('\n', start)
  const headEnd = newline === -1 || newline > end ? end : newline - (source[newline - 1] === '\r' ? 1 : 0)
  const head = parseCalloutHead(source.slice(start, headEnd))
  if (!head) return null

  const rest: PhrasingContent[] = []
  for (const child of first.children) {
    const from = child.position?.start.offset ?? 0
    const to = child.position?.end.offset ?? 0
    if (from >= headEnd) rest.push(child)
    else if (to <= headEnd || child.type === 'break') continue
    else if (child.type === 'text' && child.value.includes('\n')) {
      const after = child.value.slice(child.value.indexOf('\n') + 1)
      if (after) rest.push({ type: 'text', value: after })
    }
    else return null
  }
  const parts: SourcePart[] = []
  if (rest.length) {
    // The body's first line, past its `>` markers.
    const lineStart = newline + 1
    const marks = new RegExp(`^(?:[ \\t]*>){0,${depth}}[ \\t]*`).exec(source.slice(lineStart, end))![0]
    const blocks = paragraphToBlocks({ type: 'paragraph', children: rest }, source, depth, source.slice(lineStart + marks.length, end))
    parts.push({ blocks, start: lineStart + marks.length, end })
  }
  parts.push(...node.children.slice(1).map(child => partOf(child, source, depth)))
  return block({
    type: 'callout',
    calloutKind: head.kind,
    fold: head.fold,
    text: head.title,
    children: withSources(parts, source, node.position?.end.offset ?? 0, node.position?.start.offset ?? 0),
  })
}

/** A quote (or callout) in one of the list's items, nested lists included. */
function hasQuote(list: List): boolean {
  return list.children.some(item => item.children.some(child =>
    child.type === 'blockquote' || (child.type === 'list' && hasQuote(child))))
}

/**
 * Flatten a mdast list tree into one top-level list block per item (Notion-style).
 * Nested lists become siblings with a higher `indent`.
 */
function flattenList(list: List, depth: number, source: string, quotes = 0): BlockNode[] {
  const result: BlockNode[] = []
  for (const item of list.children) {
    const isTask = item.checked === true || item.checked === false
    const type = isTask
      ? 'taskList'
      : list.ordered
        ? 'orderedList'
        : 'bulletList'
    result.push(...flattenListItem(item, type, depth, source, quotes))
  }
  return result
}

function flattenListItem(
  item: ListItem,
  type: 'bulletList' | 'orderedList' | 'taskList',
  depth: number,
  source: string,
  quotes: number,
): BlockNode[] {
  const result: BlockNode[] = []
  let paragraphInlines: InlineNode[] | null = null
  const nestedLists: List[] = []
  const otherBlocks: BlockNode[] = []

  for (const child of item.children) {
    if (child.type === 'paragraph') {
      if (paragraphInlines === null) {
        paragraphInlines = phrasingToInlines(child.children, source, quotes)
      }
      else {
        paragraphInlines = [
          ...paragraphInlines,
          { type: 'text', value: '\n' },
          ...phrasingToInlines(child.children, source, quotes),
        ]
      }
    }
    else if (child.type === 'list') {
      nestedLists.push(child)
    }
    else {
      otherBlocks.push(...blockFromTopLevel(child as Content, source, quotes))
    }
  }

  result.push(block({
    type,
    indent: depth,
    checked: type === 'taskList' ? Boolean(item.checked) : undefined,
    children: [{
      id: createBlockId(),
      type: 'listItem',
      children: [{
        id: createBlockId(),
        type: 'paragraph',
        inlines: paragraphInlines ?? [{ type: 'text', value: '' }],
      }],
    }],
  }))

  for (const nested of nestedLists) {
    result.push(...flattenList(nested, depth + 1, source, quotes))
  }

  result.push(...otherBlocks)
  return result
}

function tableToRows(node: { children: Array<{ children: TableCell[] }> }, source: string, depth: number): TableRow[] {
  return node.children.map(row => ({
    cells: row.children.map(cell => phrasingToInlines(cell.children as PhrasingContent[], source, depth)),
  }))
}

/** `depth`: how many quotes the nodes are in (their source lines start with the `>` markers). */
export function phrasingToInlines(nodes: PhrasingContent[], source: string, depth = 0): InlineNode[] {
  return nodes.flatMap(node => {
    const converted = phrasingToInline(node, source, depth)
    if (!converted) {
      return []
    }
    return Array.isArray(converted) ? converted : [converted]
  })
}

function phrasingToInline(node: PhrasingContent, source: string, depth: number): InlineNode | InlineNode[] | null {
  switch (node.type) {
    case 'text':
      return expandTextWithWikilinks(node.value)
    case 'strong':
      return {
        type: 'strong',
        value: '',
        children: phrasingToInlines(node.children, source, depth),
      }
    case 'emphasis':
      return {
        type: 'emphasis',
        value: '',
        children: phrasingToInlines(node.children, source, depth),
      }
    case 'inlineCode':
      return { type: 'inlineCode', value: node.value }
    case 'link':
      return {
        type: 'link',
        value: '',
        url: node.url,
        children: phrasingToInlines(node.children, source, depth),
      }
    case 'image':
      return { type: 'text', value: `![${node.alt ?? ''}](${node.url})` }
    case 'break':
      return { type: 'text', value: '\n' }
    default: {
      // Inline HTML, reference links, footnote references, strikethrough…: their text as is,
      // less the `>` markers that start each of its lines in a quote (the quote writes its own).
      return { type: 'text', value: unquote(sourceOf(node, source), depth) }
    }
  }
}
