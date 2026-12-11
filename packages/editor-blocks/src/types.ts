/** Block document model for P3 editor (#56+). */
import type { CalloutFold } from './callouts'

export type BlockType =
  | 'paragraph'
  | 'heading'
  | 'bulletList'
  | 'orderedList'
  | 'taskList'
  | 'listItem'
  | 'code'
  | 'table'
  | 'noteLink'
  | 'blockquote'
  | 'divider'
  | 'image'
  /** A line that is only a link to a vault file: an attachment chip (ADR-029 § 6). */
  | 'file'
  | 'callout'
  | 'mermaid'
  | 'fallback'

export type InlineType =
  | 'text'
  | 'strong'
  | 'emphasis'
  | 'inlineCode'
  | 'link'
  | 'wikilink'

export interface InlineNode {
  type: InlineType
  value: string
  url?: string
  target?: string
  alias?: string
  children?: InlineNode[]
}

export interface TableRow {
  cells: InlineNode[][]
}

export interface BlockNode {
  id: string
  type: BlockType
  /** Heading depth (1–6). */
  level?: number
  /**
   * Nesting depth for list item blocks (0 = top-level).
   * Used by bulletList / orderedList / taskList when each block is a single list item.
   */
  indent?: number
  /** GFM task list checked state. */
  checked?: boolean
  lang?: string | null
  text?: string
  inlines?: InlineNode[]
  children?: BlockNode[]
  rows?: TableRow[]
  /**
   * `fallback`: the source of a node the editor does not model, written back as is. `file`: its
   * link as written (`[name](path)`, `[[target|name]]`), also written back as is.
   */
  raw?: string
  /** Image / link URL; `file`: the link's target. */
  url?: string
  /** Image alt text; `file`: the link's text (plain), '' when it has none. */
  alt?: string
  /** Image title attribute. */
  title?: string
  /** Image: an Obsidian embed `![[url|alt]]` instead of `![alt](url)`; `file`: a wikilink `[[url|alt]]`. */
  embed?: boolean
  /** Embed: Obsidian's size suffix as written (`300`, `300x200`: width, then height). */
  size?: string
  /** Image: a placeholder while this file uploads (its name); written as nothing. */
  uploading?: string
  /**
   * `callout`: a quote holding blocks (`children`). With a kind it is an Obsidian callout
   * (`note`, `tip`, `warning`…, as written; `text` is its title's Markdown); without, a plain
   * quote with more than paragraphs.
   */
  calloutKind?: string
  /** Callout fold marker: `+` open, `-` closed, '' not foldable. */
  fold?: CalloutFold
  /** Where a loaded block came from: an unchanged node saves as its source (`serializeDocument`). */
  source?: BlockSource
}

/**
 * The top-level Markdown node a block was read from. One node can give several blocks (a
 * list gives one per item): `part` of `parts`, all with the same node data.
 */
export interface BlockSource {
  /** The Markdown the document was read from. */
  doc: string
  /** The node's index among the document's top-level nodes (or its quote's children). */
  index: number
  /** In a quote: the quote's start offset (its children are siblings). */
  parent?: number
  part: number
  parts: number
  /** The block's type when read. */
  type: BlockType
  /** The node's source slice: `doc.slice(start, end)`. */
  start: number
  end: number
  /** `blocksToMarkdown` of the node's blocks when read: equal again means unchanged. */
  markdown: string
  /** What follows the last node of the document (its final line ending) or of the quote. */
  tail: string
}

export interface BlockDocument {
  blocks: BlockNode[]
}

export interface RoundTripResult {
  input: string
  output: string
  blocks: BlockNode[]
}
