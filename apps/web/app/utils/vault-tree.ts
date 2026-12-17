import { isKanbanBoard } from '@fluffmind/kanban'

import type { AttachmentEntry } from './attachments'
import type { NoteSummary } from './vault-types'

export interface VaultTreeNode {
  /** `page` is a note; `html` an HTML page file (ADR-033). */
  kind: 'folder' | 'page' | 'file' | 'html'
  /** Display label (last path segment; a file keeps its extension). */
  name: string
  /** Folder path (no trailing slash), full note id for notes, vault path for files. */
  path: string
  /** A file's size in bytes (an attachment, MR2). */
  size?: number
  noteId?: string
  href: string
  title: string
  /** A Kanban board note (its own icon in the tree). */
  board?: boolean
  children: VaultTreeNode[]
}

interface MutableFolder {
  kind: 'folder'
  name: string
  path: string
  children: Entries
}

interface MutableFile {
  kind: 'file' | 'html'
  name: string
  path: string
  size: number
}

type Entries = Map<string, MutableFolder | MutablePage | MutableFile>

interface MutablePage {
  kind: 'page'
  name: string
  path: string
  noteId: string
  href: string
  title: string
  board: boolean
}

// A board is a note: never `/boards/`, whose redirect looped with the board's Markdown view (UI-7).
function noteHref(note: NoteSummary): string {
  return `/notes/${note.id}`
}

function compareNodes(a: VaultTreeNode, b: VaultTreeNode): number {
  // Folders first; notes and files then sort together by name (D3a).
  if ((a.kind === 'folder') !== (b.kind === 'folder')) {
    return a.kind === 'folder' ? -1 : 1
  }
  return a.name.localeCompare(b.name, undefined, { sensitivity: 'base' })
}

function mutableToNodes(map: Entries): VaultTreeNode[] {
  const nodes: VaultTreeNode[] = []

  for (const entry of map.values()) {
    if (entry.kind === 'folder') {
      nodes.push({
        kind: 'folder',
        name: entry.name,
        path: entry.path,
        href: '',
        title: entry.name,
        children: mutableToNodes(entry.children),
      })
    } else if ('size' in entry) {
      nodes.push({ kind: entry.kind, name: entry.name, path: entry.path, size: entry.size, href: '', title: entry.name, children: [] })
    } else {
      nodes.push({
        kind: 'page',
        name: entry.name,
        path: entry.path,
        noteId: entry.noteId,
        href: entry.href,
        title: entry.title,
        board: entry.board,
        children: [],
      })
    }
  }

  return nodes.sort(compareNodes)
}

function getOrCreateFolder(
  root: Entries,
  segments: string[],
): Entries {
  let current = root

  for (let index = 0; index < segments.length; index++) {
    const segment = segments[index]!
    const folderPath = segments.slice(0, index + 1).join('/')
    const existing = current.get(segment)

    if (existing?.kind === 'folder') {
      current = existing.children
      continue
    }

    const folder: MutableFolder = {
      kind: 'folder',
      name: segment,
      path: folderPath,
      children: new Map(),
    }
    current.set(segment, folder)
    current = folder.children
  }

  return current
}

/**
 * A special folder (MR2, ADR-029): any `attachments` folder, or the vault's templates folder
 * (`templates`; none when undefined). "Show special folders" off hides them and what they
 * hold; any other folder stays.
 */
export function isSpecialFolder(path: string, templates?: string): boolean {
  if (path.split('/').includes('attachments')) return true
  return !!templates && (path === templates || path.startsWith(`${templates}/`))
}

/**
 * Builds a virtual folder tree from flat note summaries, explicit folder paths and attachment
 * files (a folder holding only files appears). `special.show` false leaves out the special
 * folders and what is in them, but never a folder that only holds one.
 */
export function buildVaultTree(
  notes: NoteSummary[],
  folderPaths: string[] = [],
  files: AttachmentEntry[] = [],
  special: { show: boolean, templates?: string } = { show: true },
  pages: AttachmentEntry[] = [],
): VaultTreeNode[] {
  const root: Entries = new Map()
  /**
   * The folder entries of `folder` a hidden-special-folders tree holds: null when the folder is
   * (or sits in) a special one. Its ancestors above the first special folder are created
   * anyway: a parent known only through an `attachments/` folder stays, to take "New note here".
   */
  function parentOf(folder: string[]): Entries | null {
    const first = special.show ? -1 : folder.findIndex((_, n) => isSpecialFolder(folder.slice(0, n + 1).join('/'), special.templates))
    const shown = first === -1 ? folder : folder.slice(0, first)
    const entries = shown.length > 0 ? getOrCreateFolder(root, shown) : root
    return first === -1 ? entries : null
  }

  for (const folderPath of folderPaths) {
    const segments = folderPath.split('/').filter(Boolean)
    if (segments.length > 0) parentOf(segments)
  }

  const entries = [
    ...files.map(f => ({ kind: 'file' as const, ...f })),
    ...pages.map(p => ({ kind: 'html' as const, ...p })),
  ]
  for (const file of entries) {
    const segments = file.path.split('/').filter(Boolean)
    if (segments.length === 0) continue
    const parent = parentOf(segments.slice(0, -1))
    if (!parent) continue
    const name = segments[segments.length - 1]!
    // Its own key: a note `a.png` and the file `a.png` are two rows.
    parent.set(`\0file:${name}`, { kind: file.kind, name, path: file.path, size: file.size })
  }

  for (const note of notes) {
    const segments = note.id.split('/').filter(Boolean)
    if (segments.length === 0) continue

    const pageName = segments[segments.length - 1]!
    const parent = parentOf(segments.slice(0, -1))
    if (!parent) continue

    parent.set(pageName, {
      kind: 'page',
      name: pageName,
      path: note.id,
      noteId: note.id,
      href: noteHref(note),
      title: note.title,
      board: isKanbanBoard(note.frontmatter),
    })
  }

  return mutableToNodes(root)
}

export function sanitizeFolderQuery(value: unknown): string | null {
  if (typeof value !== 'string') return null
  const trimmed = value.trim().replace(/^\/+|\/+$/g, '')
  if (!trimmed) return null

  const segments = trimmed.split('/')
  for (const segment of segments) {
    if (!segment || segment === '.' || segment === '..') {
      return null
    }
  }

  return trimmed
}

export function prefixNoteId(slug: string, folder: string | null): string {
  if (!folder) return slug
  return `${folder}/${slug}`
}

export function slugifyFolderName(name: string): string {
  return name
    .normalize('NFKD')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .slice(0, 60) || 'dossier'
}
