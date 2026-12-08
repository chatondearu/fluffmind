// Module paths, not the package entry: it also exports the Vue components, which a unit test
// cannot load.
import { createEmptyBlock, isBlockEmpty, setBlockPlainText } from '@fluffmind/editor-blocks/src/block-text'
import { serializeDocument } from '@fluffmind/editor-blocks/src/document'
import { markdownProcessor } from '@fluffmind/editor-blocks/src/remark'
import type { BlockNode } from '@fluffmind/editor-blocks/src/types'

// A note's displayed title (owner decision 2026-12-08), the binary's rule
// (`crates/fluffmind-server/src/parser.rs`), same case table (`fixtures/note-titles.json`):
// the frontmatter `title`, else a `# ` heading on the first non-blank line, else the file name.

/**
 * The frontmatter `title` when it is a non-empty scalar, trimmed; `text` is the scalar as
 * written in the YAML (`2024-01-02`, `1e3`), which wins over its parsed value.
 */
export function frontmatterTitle(frontmatter: Record<string, unknown>, text?: string | null): string | null {
  const value = frontmatter.title
  if (typeof value !== 'string' && typeof value !== 'number' && typeof value !== 'boolean') return null
  return (text ?? String(value)).trim() || null
}

const BOM = String.fromCharCode(0xFEFF)

/** Rust's `char::is_whitespace` on every character: JS `\s` has the BOM and lacks U+0085. */
function isBlank(line: string): boolean {
  return /^[\s\x85]*$/.test(line) && !line.includes(BOM)
}

function firstLine(content: string): string | undefined {
  return content.split(/\r?\n/).find(line => !isBlank(line))
}

/** The first non-blank line is a level-1 ATX heading: exactly `# ` (not `##`, `#tag`, setext). */
export function opensWithH1(content: string): boolean {
  return firstLine(content)?.startsWith('# ') ?? false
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

/** The first-line `# ` heading as plain text; `null` when there is none or it is blank. */
export function headingTitle(content: string): string | null {
  if (!opensWithH1(content)) return null
  // The whole note is parsed: a footnote reference in the heading resolves, as in the binary.
  const root = markdownProcessor.parse(content) as MdNode
  const heading = root.children?.find(node => node.type === 'heading')
  return (heading ? plainText(heading).trim() : '') || null
}

/** `frontmatterTitle` is the result of `frontmatterTitle()`; the page title's placeholder uses it too. */
export function noteDisplayTitle(note: { id: string, frontmatterTitle: string | null, content: string }): string {
  return note.frontmatterTitle || headingTitle(note.content) || noteFileName(note.id)
}

// --- The page title -----------------------------------------------------------------------

/** The page title edits a scalar frontmatter `title` (even empty), else the first-line heading. */
export function titleInFrontmatter(frontmatter: Record<string, unknown>): boolean {
  return ['string', 'number', 'boolean'].includes(typeof frontmatter.title)
}

/** The frontmatter `title` of a loaded note: its value and, when it names the note, its text. */
export interface WrittenTitle { value: unknown, text: string | null }

/**
 * What the page title shows: the frontmatter `title` as written while it is the loaded value
 * (the binary's text, not the JSON `2024-01-02T00:00:00.000Z`), else as typed; or the heading.
 */
export function pageTitle(frontmatter: Record<string, unknown>, written: WrittenTitle, headingText: string): string {
  if (!titleInFrontmatter(frontmatter)) return headingText
  const value = frontmatter.title
  return Object.is(value, written.value) && written.text !== null ? written.text : String(value)
}

/** The first-line `# ` heading out of the body: its block, its line as written, its text. */
export interface TitleHeading { block: BlockNode, source: string, text: string }

/** Takes a first-line `# ` heading out of the body (`markdown` is what `blocks` were read from). */
export function takeTitleHeading(blocks: BlockNode[], markdown: string): { heading: TitleHeading | null, bodyBlocks: BlockNode[] } {
  const first = blocks[0]
  if (!opensWithH1(markdown) || first?.type !== 'heading' || (first.level ?? 1) !== 1)
    return { heading: null, bodyBlocks: blocks }
  return {
    heading: { block: first, source: firstLine(markdown)!, text: headingTitle(markdown) ?? '' },
    bodyBlocks: blocks.slice(1),
  }
}

/** The title line to write: the heading as written until its text is edited, `# text` after. */
function titleLine(heading: TitleHeading | null, text: string): string | null {
  if (heading && text === heading.text) return heading.source
  return text.trim() ? `# ${text.trim()}` : null
}

/** The note body: the title line (none when empty), then the blocks. */
export function documentMarkdown(heading: TitleHeading | null, text: string, blocks: BlockNode[]): string {
  // An unedited heading read from the file goes back with the body: the text around it too.
  if (heading?.block.source && text === heading.text) return serializeDocument({ blocks: [heading.block, ...blocks] })
  const line = titleLine(heading, text)
  const body = serializeDocument({ blocks })
  if (line === null) return body
  return body ? `${line}\n\n${body}` : line
}

/** A `title` now names the note: its heading goes back to the body as a normal block. */
export function headingToBody(heading: TitleHeading | null, text: string, blocks: BlockNode[]): BlockNode[] {
  if (titleLine(heading, text) === null) return blocks
  const block = heading && text === heading.text ? heading.block : setBlockPlainText(createEmptyBlock('heading', 1), text.trim())
  return [block, ...blocks]
}

/** The blocks with the title as their first block, for emptiness checks and a new note's id. */
export function blocksWithTitle(title: string, bodyBlocks: BlockNode[]): BlockNode[] {
  const trimmed = title.trim()
  if (!trimmed) return bodyBlocks
  return [setBlockPlainText(createEmptyBlock('heading', 1), trimmed), ...bodyBlocks]
}

export function isBodyEmpty(blocks: BlockNode[]): boolean {
  const meaningful = blocks.filter(block => !(block.type === 'paragraph' && isBlockEmpty(block)))
  return meaningful.length === 0
}
