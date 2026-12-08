import { blocksToMarkdown } from './blocks-to-markdown'
import { stripTrailingEmptyBlocks } from './block-markdown'
import { createBlockId } from './ids'
import { isListBlock } from './list-utils'
import { blockFromTopLevel } from './mdast-to-blocks'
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
  const tail = markdown.slice(ast.children.at(-1)?.position?.end.offset ?? markdown.length)
  const blocks = ast.children.flatMap((node, index) => {
    const parts = assignBlockIds(blockFromTopLevel(node, markdown))
    const source = {
      doc: markdown,
      index,
      parts: parts.length,
      start: node.position?.start.offset ?? 0,
      end: node.position?.end.offset ?? 0,
      markdown: blocksToMarkdown(parts),
      tail,
    }
    return parts.map((block, part) => ({ ...block, source: { ...source, part, type: block.type } }))
  })
  return { blocks }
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
    block.source?.doc === source.doc && block.source.index === source.index
    && block.source.part === part && block.type === block.source.type)
  return whole ? run.length : 0
}

/** Two nodes that followed each other in the file: the text between them is kept. */
function adjacent(a: Segment, b: Segment): boolean {
  return Boolean(a.node && b.node && a.node.doc === b.node.doc && b.node.index === a.node.index + 1)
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
  let out = ''
  let previous: Segment | undefined
  for (const segment of segments(blocks)) {
    const { node } = segment
    const text = node && segment.unchanged
      ? node.doc.slice(node.start, node.end)
      : blocksToMarkdown(segment.blocks).replace(/\r?\n/g, eol)
    if (!text) continue
    if (previous) out += adjacent(previous, segment) ? node!.doc.slice(previous.node!.end, node!.start) : eol + eol
    else if (node?.index === 0) out += node.doc.slice(0, node.start)
    out += text
    previous = segment
  }
  return out && read ? out + read.tail : out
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
