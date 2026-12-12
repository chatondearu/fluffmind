import { blocksToMarkdown } from './blocks-to-markdown'
import { parseMarkdownToDocument } from './document'
import { embedSize } from './files'
import type { BlockNode } from './types'

// Embed or link (PRD-048 § 6, R4): a file line shows the file (`![](x)`, an image block) or a
// chip (`[name](x)`, a file block); one action switches by its leading `!` alone.

/** `[[target]]`, `[[target|text]]`, with or without the `!`. */
const WIKILINK = /^(!?)(\[\[[^[\]|\n]+((?:\|[^[\]\n]*)?)\]\])$/
/** `[text](destination)`, with or without the `!`; `text` may hold escaped brackets. */
const MARKDOWN = /^(!?)\[((?:\\.|[^\\\]])*)\]\(([^\n]*)\)$/

/** A link destination's file name (`<a b.pdf>` and a title allowed), decoded when it can be. */
function fileName(destination: string): string {
  const trimmed = destination.trim()
  const path = trimmed.startsWith('<') ? trimmed.slice(1, trimmed.indexOf('>') === -1 ? undefined : trimmed.indexOf('>')) : trimmed.split(/\s/)[0]!
  const name = path.split(/[?#]/)[0]!.split('/').pop() ?? ''
  try {
    return decodeURIComponent(name)
  }
  catch {
    return name
  }
}

/**
 * The same file line as an embed (adds the leading `!`) or a link (removes it): `[text](p)`,
 * `[[t]]`, `[[t|text]]` and their `!` forms, byte for byte otherwise; an empty Markdown link
 * text becomes the file name when it turns into a link (`![](a/x.pdf)` → `[x.pdf](a/x.pdf)`).
 * Null for anything else, and for a wikilink whose last part is a size (`![[x.png|300]]`: a
 * conversion would change what it means).
 */
export function toggleEmbed(source: string): string | null {
  const wiki = WIKILINK.exec(source)
  if (wiki) {
    if (embedSize(wiki[3]!.split('|').pop()).width) return null
    return wiki[1] ? wiki[2]! : `!${wiki[2]}`
  }
  const md = MARKDOWN.exec(source)
  if (!md) return null
  if (!md[1]) return `!${source}`
  const text = md[2] || fileName(md[3]!).replace(/[\\[\]]/g, '\\$&')
  return `[${text}](${md[3]})`
}

/**
 * An image block (`![…]`) or a file block (a chip) as the other one, keeping its id; null when
 * its line does not switch (`toggleEmbed`) or would not read back as the other kind (a web
 * image, a size).
 */
export function toggleFileBlock(block: BlockNode): BlockNode | null {
  if (block.uploading || (block.type !== 'image' && block.type !== 'file')) return null
  const next = toggleEmbed(blocksToMarkdown([block]))
  if (next === null) return null
  const [read, ...rest] = parseMarkdownToDocument(next).blocks
  const other = block.type === 'image' ? 'file' : 'image'
  return read && !rest.length && read.type === other ? { ...read, id: block.id } : null
}

export type FileMenuItem = 'edit' | 'showEmbed' | 'showLink' | 'open' | 'deleteFile'

/**
 * The context menu and `⋯` of an image, PDF or chip line (PRD-048 § 12): a writer's Edit and
 * Show as embed / Show as link (when the line switches), Open (when the file opens), and Delete
 * file (`deleteFile`: a writer on a local vault). A reader gets Open only.
 */
export function fileMenuItems(block: BlockNode, opts: { readonly: boolean, open: boolean, deleteFile: boolean }): FileMenuItem[] {
  const writer = !opts.readonly && !block.uploading
  const items: FileMenuItem[] = writer ? ['edit'] : []
  if (writer && toggleFileBlock(block)) items.push(block.type === 'image' ? 'showLink' : 'showEmbed')
  if (opts.open) items.push('open')
  if (writer && opts.deleteFile) items.push('deleteFile')
  return items
}

/**
 * A chip after its Edit form (decision 1): its line in the same form, Markdown link or wikilink,
 * with link text `text` and target `path`; a wikilink that cannot hold them (`[`, `]`, `|` or a
 * line break) becomes a Markdown link.
 */
export function editFileBlock(block: BlockNode, text: string, path: string): BlockNode {
  if (block.embed && !/[[\]|\n]/.test(path) && !/[[\]\n]/.test(text))
    return { ...block, url: path, alt: text, raw: text ? `[[${path}|${text}]]` : `[[${path}]]` }
  const escaped = text.replace(/[\\[\]]/g, '\\$&')
  const destination = /[\s()]/.test(path) ? `<${path.replace(/[<>]/g, '\\$&')}>` : path
  return { ...block, embed: false, url: path, alt: text, raw: `[${escaped}](${destination})` }
}
