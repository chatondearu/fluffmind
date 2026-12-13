// Vault attachments in notes (PRD-046 § 6 "Resolution", ADR-026 § 2, 5): pure helpers.
import { ATTACHMENT_EXTENSIONS } from '@fluffmind/editor-blocks/src/files'

/** `GET /api/attachments` (attachments.rs). */
export interface AttachmentEntry { path: string, size: number }

/** A target → the attachment's vault path, or why none. */
export type AttachmentResolution = { path: string } | { missing: true } | { ambiguous: number }

const IMAGE_EXTENSIONS = new Set(['png', 'jpg', 'jpeg', 'gif', 'webp', 'avif', 'svg'])
/** The file picker's `accept`. */
export const ATTACHMENT_ACCEPT = ATTACHMENT_EXTENSIONS.map(ext => `.${ext}`).join(',')
/** The upload cap (26 214 400 bytes); the binary stays the authority. */
export const MAX_ATTACHMENT_BYTES = 25 * 1024 * 1024

function extension(name: string): string {
  const dot = name.lastIndexOf('.')
  return dot === -1 ? '' : name.slice(dot + 1).toLowerCase()
}

export function isAllowedAttachment(name: string): boolean {
  return (ATTACHMENT_EXTENSIONS as readonly string[]).includes(extension(name))
}

export function isImageAttachment(path: string): boolean {
  return IMAGE_EXTENSIONS.has(extension(path))
}

export function isPdfAttachment(path: string): boolean {
  return extension(path) === 'pdf'
}

/**
 * Where a vault file opens from a note, Rendered or Markdown mode alike (card
 * inline-file-link-alt-click, owner decision 2026-12-13): a plain open is its media page (the right
 * pane from pane 1, as a note link), Alt the right pane, ⌘/Ctrl, Shift or middle-click the raw file
 * in a new tab.
 */
export function fileOpen(how: 'here' | 'tab' | 'right', pane: 0 | 1): 'page' | 'right' | 'raw' {
  if (how === 'tab') return 'raw'
  return how === 'right' || pane === 1 ? 'right' : 'page'
}

/**
 * A vault path the media page may put in a URL (card media-5): no empty, `.` or `..` segment and
 * none starting with a dot (the index never lists those), so the browser cannot resolve its
 * `src` to another same-origin path.
 */
export function safeVaultPath(path: string): boolean {
  return path.split('/').every(segment => segment !== '' && !segment.startsWith('.'))
}

function fileName(path: string): string {
  return path.slice(path.lastIndexOf('/') + 1)
}

/**
 * What the `[[` picker inserts for an attachment (PRD-046 § 6): its file name, or its vault path
 * when another file has that name (any case), Obsidian's shortest unique form.
 */
export function attachmentLinkText(path: string, attachments: AttachmentEntry[]): string {
  const name = fileName(path)
  const lower = name.toLowerCase()
  return attachments.some(a => a.path !== path && fileName(a.path).toLowerCase() === lower) ? path : name
}

/**
 * The Markdown the `[[` picker writes for an attachment from note `noteId`: `[[target]]`
 * (`attachmentLinkText`), or, when the target holds a character a wikilink reads as syntax
 * (`Invoice #12.pdf` would link note `Invoice `), a Markdown link to its note-relative path,
 * percent-encoded (ADR-026 § 2).
 */
export function attachmentLink(noteId: string, path: string, attachments: AttachmentEntry[]): string {
  const target = attachmentLinkText(path, attachments)
  if (!/[#|[\]^]/.test(target)) return `[[${target}]]`
  return `[${fileName(path).replace(/[[\]\\]/g, '\\$&')}](${encodeLinkPath(relativeLink(noteId, path))})`
}

/**
 * A path as the app writes it in a Markdown link: each segment `encodeURIComponent`, parentheses
 * too. The binary's link rewrite (`relink.rs`) writes the same (`fixtures/link-encoding.json`).
 */
export function encodeLinkPath(path: string): string {
  return path.split('/')
    .map(segment => encodeURIComponent(segment).replace(/[()]/g, c => `%${c.charCodeAt(0).toString(16).toUpperCase()}`))
    .join('/')
}

/** `a/./b/../c` → `a/c`; null when `..` climbs above the vault root. */
function normalize(path: string): string | null {
  const out: string[] = []
  for (const segment of path.split('/')) {
    if (segment === '' || segment === '.') continue
    if (segment !== '..') out.push(segment)
    else if (!out.pop()) return null
  }
  return out.join('/')
}

function folderOf(noteId: string): string {
  const slash = noteId.lastIndexOf('/')
  return slash === -1 ? '' : noteId.slice(0, slash)
}

/** The only attachment with this file name (any case), like `resolveWikilink`. */
function byName(name: string, attachments: AttachmentEntry[]): AttachmentResolution {
  const lower = name.toLowerCase()
  const hits = attachments.filter(a => a.path.slice(a.path.lastIndexOf('/') + 1).toLowerCase() === lower)
  if (hits.length === 1) return { path: hits[0]!.path }
  return hits.length ? { ambiguous: hits.length } : { missing: true }
}

/**
 * A written target → an attachment (PRD-046 § 6). Markdown (`embed` false): the percent-decoded
 * path relative to the note's folder (`..` above the vault root: unresolved), else from the
 * vault root, else the only file with that name. Obsidian (`![[target]]`, `[[target]]`): the
 * exact vault path, else the only file with that name (any case). `|alt` and `#heading` are
 * not part of the target.
 */
export function resolveAttachment(noteId: string, target: string, embed: boolean, attachments: AttachmentEntry[]): AttachmentResolution {
  const paths = new Set(attachments.map(a => a.path))
  if (embed) {
    const name = target.split('|')[0]!.split('#')[0]!.trim()
    const exact = normalize(name)
    // `[[../../etc/passwd.pdf]]`: never the file of that name elsewhere.
    if (exact === null) return { missing: true }
    if (paths.has(exact)) return { path: exact }
    return name ? byName(name.slice(name.lastIndexOf('/') + 1), attachments) : { missing: true }
  }
  const raw = target.split(/[?#]/)[0]!.trim()
  let path = raw
  try {
    path = decodeURIComponent(raw)
  }
  catch {
    // A stray `%`: the path as written.
  }
  const relative = normalize(`${folderOf(noteId)}/${path}`)
  if (relative === null) return { missing: true }
  if (paths.has(relative)) return { path: relative }
  const fromRoot = normalize(path)
  if (fromRoot && paths.has(fromRoot)) return { path: fromRoot }
  const name = path.slice(path.lastIndexOf('/') + 1)
  return name ? byName(name, attachments) : { missing: true }
}

/**
 * The upload call for a file added to note `noteId` (ADR-029 § 1): into `attachments/` of the
 * note's folder; a note at the vault root names no folder (the vault's own target).
 */
export function uploadPath(name: string, noteId: string): string {
  const folder = folderOf(noteId)
  return `attachments?name=${encodeURIComponent(name)}${folder ? `&folder=${encodeURIComponent(folder)}` : ''}`
}

/** The note-relative link the app writes (ADR-026 § 2): `../attachments/a.png` from `projects/plan`. */
export function relativeLink(noteId: string, attachmentPath: string): string {
  const from = folderOf(noteId).split('/').filter(Boolean)
  const to = attachmentPath.split('/')
  let common = 0
  while (common < from.length && common < to.length - 1 && from[common] === to[common]) common++
  return [...Array.from({ length: from.length - common }, () => '..'), ...to.slice(common)].join('/')
}

/** A pasted file with the browser's default name (`image.png`) gets `pasted-YYYYMMDD-HHMMSS.png`. */
export function uploadName(name: string, pasted: boolean, now = new Date()): string {
  const generic = /^image\.([a-z0-9]+)$/i.exec(name)
  if (!pasted || !generic) return name
  const pad = (n: number) => String(n).padStart(2, '0')
  const date = `${now.getFullYear()}${pad(now.getMonth() + 1)}${pad(now.getDate())}`
  const time = `${pad(now.getHours())}${pad(now.getMinutes())}${pad(now.getSeconds())}`
  return `pasted-${date}-${time}.${generic[1]!.toLowerCase()}`
}

/** Why an upload failed, as an `editor.upload.*` message key. */
export type UploadError = 'tooLarge' | 'type' | 'permission' | 'vaultFull' | 'network' | 'failed'

/** Checked before sending (the binary checks again): type by extension, then size. */
export function uploadPrecheck(file: Pick<File, 'name' | 'size'>): UploadError | null {
  if (!isAllowedAttachment(file.name)) return 'type'
  return file.size > MAX_ATTACHMENT_BYTES ? 'tooLarge' : null
}

/** A failed upload's HTTP status (none: the request never got an answer). */
export function uploadError(status: number | undefined): UploadError {
  switch (status) {
    case undefined: return 'network'
    case 413: return 'tooLarge'
    case 415: return 'type'
    case 401:
    case 403: return 'permission'
    case 507: return 'vaultFull'
    default: return 'failed'
  }
}
