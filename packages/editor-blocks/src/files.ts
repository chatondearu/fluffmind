import { sanitizeLinkUrl } from './inline-dom'
import type { BlockNode } from './types'

/** The file types a vault serves and accepts (ADR-026 § 5). */
export const ATTACHMENT_EXTENSIONS = ['png', 'jpg', 'jpeg', 'gif', 'webp', 'avif', 'svg', 'pdf'] as const

const IMAGE_EXTENSIONS: readonly string[] = ['png', 'jpg', 'jpeg', 'gif', 'webp', 'avif', 'svg']

function extensionOf(target: string): string {
  const name = target.split('#')[0]!.trim()
  const dot = name.lastIndexOf('.')
  return dot === -1 ? '' : name.slice(dot + 1).toLowerCase()
}

/** A target naming an attachment by its extension (`photo.PNG`, `doc.pdf#page=2`), not a note. */
export function isAttachmentTarget(target: string): boolean {
  return (ATTACHMENT_EXTENSIONS as readonly string[]).includes(extensionOf(target))
}

/** A target naming an image by its extension: an upload of it is an image line, else a chip. */
export function isImageTarget(target: string): boolean {
  return IMAGE_EXTENSIONS.includes(extensionOf(target.split('?')[0]!))
}

/**
 * A `file` block (an attachment chip) for an uploaded file: `[name](url)`, the name's `[`, `]`
 * and `\` escaped, a URL with spaces or parentheses in `<…>` (as an image line is written).
 */
export function fileLinkBlock(id: string, name: string, url: string): BlockNode {
  const text = name.replace(/[\\[\]]/g, '\\$&')
  const destination = /[\s()]/.test(url) ? `<${url.replace(/[<>]/g, '\\$&')}>` : url
  return { id, type: 'file', url, alt: name, raw: `[${text}](${destination})` }
}

/** Obsidian's size suffix `|300` or `|300x200` (the image's width, then height), not an alt. */
export function embedSize(size: string | undefined): { width?: number, height?: number } {
  const match = /^(\d+)(?:x(\d+))?$/.exec(size ?? '')
  return match ? { width: Number(match[1]), height: match[2] ? Number(match[2]) : undefined } : {}
}

/**
 * What an image block shows for its target (ADR-026 § 2). `path`: the vault attachment it
 * names, which a writer may delete.
 */
export type FileView =
  /** `size`: a vault file's, in bytes (an attachment chip shows it). */
  | { src: string, path?: string, size?: number }
  /** A vault PDF: the `pdf-frame`, or the `attachment-card` where it cannot show inline. */
  | { pdf: string, path: string, size: number }
  /**
   * Not shown: `missing`, `ambiguous` (`count` files share its name), `unsafe` (a refused URL)
   * or `file` (a vault file that is not an image: `open` opens it).
   */
  | { broken: 'missing' | 'ambiguous' | 'unsafe' | 'file', count?: number, open?: string, path?: string }

/**
 * How a vault PDF shows (ADR-026 § 5): the browser's viewer in a frame, or the card below 768px
 * and where the browser has no inline viewer (`navigator.pdfViewerEnabled`, false in headless
 * Chromium; absent in older browsers, which get the frame).
 */
export function pdfLayout(narrow: boolean, pdfViewerEnabled: boolean | undefined): 'frame' | 'card' {
  return narrow || pdfViewerEnabled === false ? 'card' : 'frame'
}

/** `1536` → `1.5 KB` (decimal units, like the OS file browsers), in the browser's locale. */
export function fileSize(bytes: number, locale?: string): string {
  const [value, unit] = bytes < 1000 ? [bytes, 'byte'] : bytes < 1e6 ? [bytes / 1e3, 'kilobyte'] : [bytes / 1e6, 'megabyte']
  // `narrow` for bytes: "45B", not "45 byte".
  return new Intl.NumberFormat(locale, { style: 'unit', unit, unitDisplay: unit === 'byte' ? 'narrow' : 'short', maximumFractionDigits: 1 }).format(value)
}

/**
 * A rendered line's link to a vault file (ADR-026 § 2): a Markdown link whose relative path, or
 * a wikilink whose target, has an attachment extension. http(s) and other schemes, and a
 * protocol-relative `//host/…`, stay web links.
 */
export function attachmentLinkTarget(url: string, markdown: boolean): string | null {
  if (!markdown) return isAttachmentTarget(url) ? url : null
  const safe = sanitizeLinkUrl(url, 'image')
  if (!safe || /^[a-z][a-z0-9+.-]*:/i.test(safe.replace(/[\u0000- \u007F-\u009F]/g, ''))) return null
  return isAttachmentTarget(safe.split('?')[0]!) ? safe : null
}

/** The host app's vault files, for image blocks and uploads (PRD-046 § 6). */
export interface EditorFiles {
  /** A relative or embed target → what to show; null while the vault's file list loads. */
  resolve: (target: string, embed: boolean) => FileView | null
  /**
   * Uploads one file and answers the target to write (a note-relative path), or null when it
   * failed (the host says why). Absent: no uploads (a `read` role).
   */
  upload?: (file: File, pasted: boolean) => Promise<string | null>
  /** Deletes an attachment after the host confirms it. Absent: no "Delete file". */
  remove?: (path: string) => void
  /** The file picker's `accept`. */
  accept: string
}

/**
 * The files a paste or drop carries (`Files` among its types), else null: text, a block drag.
 * While dragging over, browsers hide the list itself: `[]`.
 */
export function transferFiles(data: Pick<DataTransfer, 'types' | 'files'> | null | undefined): File[] | null {
  if (!data || !Array.from(data.types ?? []).includes('Files')) return null
  return Array.from(data.files ?? [])
}

/**
 * The files a paste uploads: none when it also carries text (cells copied from a spreadsheet
 * or a word processor come with a picture of themselves: the text is what was meant).
 */
export function pastedFiles(data: Pick<DataTransfer, 'types' | 'files' | 'getData'> | null | undefined): File[] {
  const files = transferFiles(data)
  return files?.length && !data!.getData('text/plain') ? files : []
}

/**
 * Uploads `list` into lines after `afterBlockId` (else at the end), in order: one placeholder
 * each at once, then each becomes the target `upload` answers (an image line for an image, an
 * attachment chip `[name](target)` for any other file, ADR-029 § 7), or goes when it answers
 * null. A placeholder deleted meanwhile is left out (its file is in the vault).
 */
export async function uploadIntoBlocks(
  blocks: { get: () => BlockNode[], set: (next: BlockNode[]) => void },
  afterBlockId: string | null,
  list: File[],
  upload: (file: File) => Promise<string | null>,
  newId: () => string,
): Promise<void> {
  const placeholders: BlockNode[] = list.map(file => ({ id: newId(), type: 'image', url: '', alt: '', title: '', uploading: file.name }))
  const copy = [...blocks.get()]
  const at = afterBlockId ? copy.findIndex(block => block.id === afterBlockId) : -1
  copy.splice(at === -1 ? copy.length : at + 1, 0, ...placeholders)
  blocks.set(copy)
  for (const [i, file] of list.entries()) {
    const target = await upload(file)
    const placeholder = { ...placeholders[i]! }
    delete placeholder.uploading
    const next = [...blocks.get()]
    const index = next.findIndex(block => block.id === placeholder.id)
    if (index === -1) continue
    if (!target) next.splice(index, 1)
    else if (isImageTarget(target)) next[index] = { ...placeholder, url: target }
    // The stored file's name (the vault may have renamed it `name-1.pdf`).
    else next[index] = fileLinkBlock(placeholder.id, target.slice(target.lastIndexOf('/') + 1), target)
    blocks.set(next)
  }
}

/**
 * An attachment chip's file: through the host (a wikilink `embed` by Obsidian's rules, a
 * Markdown path relative to the note); a refused path is `unsafe`; null while the vault's list
 * loads, or with no host.
 */
export function fileView(url: string, embed: boolean, files?: EditorFiles): FileView | null {
  const target = url.trim()
  if (!target) return { broken: 'missing' }
  const safe = embed ? target : attachmentLinkTarget(target, true)
  if (!safe) return { broken: 'unsafe' }
  return files ? files.resolve(safe, embed) : null
}

/** The file picker's `accept` for `/image`: image types only. */
export const IMAGE_ACCEPT = IMAGE_EXTENSIONS.map(ext => `.${ext}`).join(',')

/** Where a view's "Open" goes (the file in a new tab); undefined when nothing opens. */
export function fileHref(view: FileView | null): string | undefined {
  if (!view) return undefined
  if ('src' in view) return view.src
  if ('pdf' in view) return view.pdf
  return view.open
}

/** The vault attachment an image block or a chip shows, when `files` lets this editor delete it. */
export function deletableFile(block: BlockNode | undefined, files: EditorFiles | undefined, readonly: boolean): string | undefined {
  if (!block || block.uploading || readonly || !files?.remove) return undefined
  if (block.type === 'image') return imageView(block.url ?? '', !!block.embed, files)?.path
  if (block.type === 'file') return fileView(block.url ?? '', !!block.embed, files)?.path
  return undefined
}

/**
 * An image block's view: http(s) URLs as they are, a relative path or an `![[embed]]` through
 * the host; a refused URL (`javascript:`, `data:`, `//host`…) is never bound to `src`.
 */
export function imageView(url: string, embed: boolean, files?: EditorFiles): FileView | null {
  const target = url.trim()
  if (!target) return null
  if (embed) return files ? files.resolve(target, true) : { broken: 'missing' }
  const safe = sanitizeLinkUrl(target, 'image')
  if (!safe) return { broken: 'unsafe' }
  if (/^https?:/i.test(safe.replace(/[\u0000- \u007F-\u009F]/g, '')) || !files) return { src: safe }
  return files.resolve(safe, false)
}
