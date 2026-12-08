// Module paths, not the package entry: it also exports the Vue components, which a unit test
// cannot load.
import { blockPlainText, createEmptyBlock, isBlockEmpty, setBlockPlainText } from '@fluffmind/editor-blocks/src/block-text'
import { markdownProcessor } from '@fluffmind/editor-blocks/src/remark'
import type { BlockNode } from '@fluffmind/editor-blocks/src/types'

// A note's displayed title (owner decision 2026-12-08), the binary's rule
// (`crates/fluffmind-server/src/parser.rs`), same case table (`fixtures/note-titles.json`):
// the frontmatter `title`, else a `# ` heading on the first non-blank line, else the file name.

/** The frontmatter `title` when it is a non-empty scalar, trimmed; a list or a map names nothing. */
export function frontmatterTitle(frontmatter: Record<string, unknown>): string | null {
  const value = frontmatter.title
  if (typeof value !== 'string' && typeof value !== 'number' && typeof value !== 'boolean') return null
  return String(value).trim() || null
}

/** The first non-blank line is a level-1 ATX heading: exactly `# ` (not `##`, `#tag`, setext). */
export function opensWithH1(content: string): boolean {
  const first = content.replace(/^\uFEFF/, '').split(/\r?\n/).find(line => line.trim())
  return first?.startsWith('# ') ?? false
}

export function noteFileName(id: string): string {
  return id.split('/').pop()!
}

interface MdNode { type: string, value?: string, alt?: string | null, children?: MdNode[] }

/** mdast `toString`, as the binary reads a heading: text, code, inline HTML, image alts. */
function plainText(node: MdNode): string {
  if (node.type === 'image') return node.alt ?? ''
  return node.value ?? node.children?.map(plainText).join('') ?? ''
}

export function noteDisplayTitle(note: { id: string, frontmatter: Record<string, unknown>, content: string }): string {
  const fromFrontmatter = frontmatterTitle(note.frontmatter)
  if (fromFrontmatter) return fromFrontmatter
  // The whole note is parsed: a footnote reference in the heading resolves, as in the binary.
  const heading = opensWithH1(note.content) ? markdownProcessor.parse(note.content).children[0] as MdNode : undefined
  return (heading ? plainText(heading).trim() : '') || noteFileName(note.id)
}

/** The page title: a `# ` heading on the first line comes out of the body; else it stays empty. */
export function splitTitleFromBlocks(blocks: BlockNode[], markdown: string): { title: string, bodyBlocks: BlockNode[] } {
  const first = blocks[0]
  if (opensWithH1(markdown) && first?.type === 'heading' && (first.level ?? 1) === 1)
    return { title: blockPlainText(first).trim(), bodyBlocks: blocks.slice(1) }
  return { title: '', bodyBlocks: blocks }
}

/** An empty title writes no heading: the note goes by its frontmatter title or file name. */
export function blocksWithTitle(title: string, bodyBlocks: BlockNode[]): BlockNode[] {
  const trimmed = title.trim()
  if (!trimmed) return bodyBlocks
  return [setBlockPlainText(createEmptyBlock('heading', 1), trimmed), ...bodyBlocks]
}

export function isBodyEmpty(blocks: BlockNode[]): boolean {
  const meaningful = blocks.filter(block => !(block.type === 'paragraph' && isBlockEmpty(block)))
  return meaningful.length === 0
}
