// Recently deleted (card history-5, ADR-036 § 6, 9): the answers of `/api/trash` and their pure helpers.

export interface TrashEntry {
  id: number
  /** `note`, `folder`, `attachment`, `page` or `file`. */
  kind: string
  path: string
  /** Unix seconds. */
  at: number
  by: { name: string } | null
  /** `app`, or `sync <target>`. */
  origin: string
  via: string
  /** How many files the entry holds. */
  files: number
  size: number
}
export interface TrashPage { entries: TrashEntry[], next: number | null }
/** One file of an entry; `note` is the note's id when `kind` is `note`. */
export interface TrashFile { path: string, kind: string, size: number, note: string | null }
export interface Restored { path: string, renamed: boolean }

/** The refusal reason of a delete the trash cannot keep (413): offer "Delete permanently". */
export const TOO_LARGE_FOR_TRASH = 'too-large-for-trash'

export function tooLargeForTrash(error: unknown): boolean {
  const { statusCode, data } = error as { statusCode?: number, data?: { reason?: string } }
  return statusCode === 413 && data?.reason === TOO_LARGE_FOR_TRASH
}

const IMAGE = /\.(?:png|jpe?g|gif|webp|avif|svg)$/i

/** How a stored file shows: its text, an image, a download (anything else), or nothing (a folder marker). */
export function previewKind(file: Pick<TrashFile, 'path' | 'kind'>): 'text' | 'image' | 'download' | 'none' {
  if (file.kind === 'marker') return 'none'
  if (file.kind === 'note') return 'text'
  return file.kind === 'attachment' && IMAGE.test(file.path) ? 'image' : 'download'
}

/** The file to show first: a note, else an image, else the first one that is not a marker. */
export function firstPreview(files: TrashFile[]): TrashFile | null {
  const shown = files.filter(f => previewKind(f) !== 'none')
  return shown.find(f => previewKind(f) === 'text') ?? shown.find(f => previewKind(f) === 'image') ?? shown[0] ?? null
}

/** A path as URL segments (the route takes `{*path}`). */
export function encodeFilePath(path: string): string {
  return path.split('/').map(encodeURIComponent).join('/')
}

export function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  const units = ['KB', 'MB', 'GB']
  let value = bytes / 1024
  let i = 0
  while (value >= 1024 && i < units.length - 1) {
    value /= 1024
    i++
  }
  return `${value < 10 ? value.toFixed(1) : Math.round(value)} ${units[i]}`
}

/** `sync <target>` entries name the target; an app delete names nobody. */
export function syncTarget(entry: Pick<TrashEntry, 'origin'>): string | null {
  return entry.origin.startsWith('sync ') ? entry.origin.slice(5) : null
}
