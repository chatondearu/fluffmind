import { stripTrailingEmptyBlocks } from './block-markdown'
import { blocksToMarkdown } from './blocks-to-markdown'
import { calloutHeadMarkdown, parseCalloutHead } from './callouts'
import { createBlockId } from './ids'
import { isListBlock } from './list-utils'
import { blockFromTopLevel, withSources } from './mdast-to-blocks'
import { markdownProcessor } from './remark'
import type { BlockDocument, BlockNode, BlockSource, RoundTripResult } from './types'

export { ensureTrailingSentinel, hasMarkdownBlockSyntax, normalizeEditorBlocks, promoteBlockFromMarkdown, stripTrailingEmptyBlocks } from './block-markdown'

export function assignBlockIds(blocks: BlockNode[]): BlockNode[] {
  return blocks.map(block => ({
    ...block,
    id: block.id || createBlockId(),
    children: block.children ? assignBlockIds(block.children) : undefined,
  }))
}

/** Each block keeps the node it came from (`BlockSource`): `serializeDocument` writes it back. */
export function parseMarkdownToDocument(markdown: string): BlockDocument {
  const ast = markdownProcessor.parse(markdown)
  const parts = ast.children.map(node => ({
    blocks: assignBlockIds(blockFromTopLevel(node, markdown)),
    start: node.position?.start.offset ?? 0,
    end: node.position?.end.offset ?? 0,
  }))
  return { blocks: withSources(parts, markdown, markdown.length) }
}

/**
 * Blocks written together. `node`: they are a whole node of the file, in place, so the text
 * around it is kept; `unchanged`: as read, so its source is written.
 */
interface Segment { blocks: BlockNode[], node?: BlockSource, unchanged?: boolean }

/**
 * How many blocks from `start` are a whole node, its parts in order and of the types read
 * (0: none). A block whose type changed is written anew with blank lines around it: the
 * file's spacing might join it to a neighbour (a heading turned into a paragraph).
 */
function wholeNode(blocks: BlockNode[], start: number): number {
  const source = blocks[start]!.source
  if (!source || source.part !== 0) return 0
  const run = blocks.slice(start, start + source.parts)
  const whole = run.length === source.parts && run.every((block, part) =>
    block.source?.doc === source.doc && block.source.index === source.index && block.source.parent === source.parent
    && block.source.part === part && block.type === block.source.type)
  return whole ? run.length : 0
}

/** Two nodes that followed each other in the file: the text between them is kept. */
function adjacent(a: Segment, b: Segment): boolean {
  return Boolean(a.node && b.node && a.node.doc === b.node.doc && a.node.parent === b.node.parent
    && b.node.index === a.node.index + 1)
}

function segments(blocks: BlockNode[]): Segment[] {
  const result: Segment[] = []
  for (let i = 0; i < blocks.length;) {
    const run = wholeNode(blocks, i)
    if (run > 0) {
      const node = blocks[i]!.source!
      const nodeBlocks = blocks.slice(i, i + run)
      result.push({ blocks: nodeBlocks, node, unchanged: blocksToMarkdown(nodeBlocks) === node.markdown })
      i += run
      continue
    }
    const last = result.at(-1)
    if (last && !last.node) last.blocks.push(blocks[i]!)
    else result.push({ blocks: [blocks[i]!] })
    i++
  }
  // List items that meet make one list: unless the file had them so, both sides are written
  // anew together (one numbering, one marker), as before.
  for (let k = result.length - 1; k > 0; k--) {
    const [a, b] = [result[k - 1]!, result[k]!]
    const lists = isListBlock(a.blocks.at(-1)!) && isListBlock(b.blocks[0]!)
    if ((!a.node && !b.node) || (lists && !adjacent(a, b))) {
      result.splice(k - 1, 2, { blocks: [...a.blocks, ...b.blocks] })
    }
  }
  return result
}

/**
 * The document as Markdown. A node whose blocks did not change is written as it was read,
 * with the text around it (blank lines, line endings), so a save only changes what the
 * user edited; edited and new blocks are serialized (`blocksToMarkdown`).
 */
export function serializeDocument(document: BlockDocument): string {
  const blocks = stripTrailingEmptyBlocks(document.blocks)
  const read = blocks.find(block => block.source)?.source
  const eol = read?.doc.includes('\r\n') ? '\r\n' : '\n'
  const out = writeSiblings(blocks, { from: 0, lead: () => '', gap: eol + eol, prefix: '', eol })
  return out && read ? out + read.tail : out
}

/** Where sibling blocks are written: the document, or a quote. */
interface Level {
  /** The text before a first sibling that was the first node read starts here. */
  from: number
  /** Before a first sibling that was not. */
  lead: (first: BlockNode) => string
  /** Between two siblings that did not follow each other. */
  gap: string
  /** Starts each line but the first of a sibling written anew (a quote's `> `). */
  prefix: string
  eol: string
}

function writeSiblings(blocks: BlockNode[], level: Level): string {
  let out = ''
  let previous: Segment | undefined
  for (const segment of segments(blocks)) {
    const { node } = segment
    const text = segmentText(segment, level)
    if (!text) continue
    if (previous) out += adjacent(previous, segment) ? node!.doc.slice(previous.node!.end, node!.start) : level.gap
    else out += node?.index === 0 ? node.doc.slice(level.from, node.start) : level.lead(segment.blocks[0]!)
    out += text
    previous = segment
  }
  return out
}

function segmentText(segment: Segment, level: Level): string {
  const { node, blocks } = segment
  if (node && segment.unchanged) return node.doc.slice(node.start, node.end)
  if (node && blocks.length === 1 && blocks[0]!.type === 'callout') return writeQuote(blocks[0]!, node, level)
  return inLevel(blocksToMarkdown(blocks), level)
}

function inLevel(markdown: string, level: Level): string {
  return markdown.split(/\r?\n/).map((line, i) => i === 0 ? line : (line ? level.prefix : level.prefix.trimEnd()) + line).join(level.eol)
}

/**
 * An edited quote or callout read from the file: its header line, and each child as read
 * when unchanged, with the text between them; an edited child is written anew, its lines
 * after the quote's `>` markers.
 */
function writeQuote(block: BlockNode, node: BlockSource, level: Level): string {
  const { doc } = node
  const lineEnd = doc.slice(node.start, node.end).search(/\r?\n/)
  const headEnd = lineEnd === -1 ? node.end : node.start + lineEnd
  const head = doc.slice(node.start, headEnd)
  const was = parseCalloutHead(head.replace(/^>[ \t]?/, ''))
  if (Boolean(was) !== Boolean(block.calloutKind)) return inLevel(blocksToMarkdown([block]), level)

  const { eol } = level
  const prefix = `${level.prefix}> `
  const blank = eol + prefix.trimEnd() + eol + prefix
  let first = ''
  let from = node.start
  let lead: Level['lead'] = () => '> '
  if (block.calloutKind) {
    const now = { kind: block.calloutKind, fold: block.fold ?? '', title: (block.text ?? '').trim() }
    const same = was!.kind === now.kind && was!.fold === now.fold && was!.title === now.title
    first = same ? head : `> ${calloutHeadMarkdown(now)}`
    from = headEnd
    // As `blocksToMarkdown`: a first child that is not a paragraph after a quote blank line.
    lead = child => child.type === 'paragraph' ? eol + prefix : blank
  }
  const children = block.children ?? []
  const body = writeSiblings(children, { from, lead, gap: blank, prefix, eol })
  const tail = children.find(child => child.source?.parent === node.start)?.source?.tail ?? ''
  return first + body + (body ? tail : '') || '>'
}

export function roundTripMarkdown(input: string): RoundTripResult {
  const { blocks } = parseMarkdownToDocument(input)
  const output = blocksToMarkdown(blocks)
  return { input, output, blocks }
}

export function normalizeMarkdown(markdown: string): string {
  return markdown
    .replace(/\r\n/g, '\n')
    .trim()
    .replace(/\n{3,}/g, '\n\n')
}
