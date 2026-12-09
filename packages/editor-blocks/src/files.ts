import { sanitizeLinkUrl } from './inline-dom'

/**
 * What an image block shows for its target (ADR-026 § 2). `path`: the vault attachment it
 * names, which a writer may delete.
 */
export type FileView =
  | { src: string, path?: string }
  /**
   * Not shown: `missing`, `ambiguous` (`count` files share its name), `unsafe` (a refused URL)
   * or `file` (a vault file that is not an image: `open` opens it).
   */
  | { broken: 'missing' | 'ambiguous' | 'unsafe' | 'file', count?: number, open?: string, path?: string }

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
