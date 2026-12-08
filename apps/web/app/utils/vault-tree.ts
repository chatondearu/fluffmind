import { isKanbanBoard } from '@fluffmind/kanban'

import type { NoteSummary } from './vault-types'

export interface VaultTreeNode {
  kind: 'folder' | 'page'
  /** Display label (last path segment). */
  name: string
  /** Folder path (no trailing slash) or full note id for pages. Empty string = workspace root. */
  path: string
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
  children: Map<string, MutableFolder | MutablePage>
}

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
  if (a.kind !== b.kind) {
    return a.kind === 'folder' ? -1 : 1
  }
  return a.name.localeCompare(b.name, undefined, { sensitivity: 'base' })
}

function mutableToNodes(map: Map<string, MutableFolder | MutablePage>): VaultTreeNode[] {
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
  root: Map<string, MutableFolder | MutablePage>,
  segments: string[],
): Map<string, MutableFolder | MutablePage> {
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

/** Builds a virtual folder tree from flat note summaries and explicit folder paths. */
export function buildVaultTree(notes: NoteSummary[], folderPaths: string[] = []): VaultTreeNode[] {
  const root = new Map<string, MutableFolder | MutablePage>()

  for (const folderPath of folderPaths) {
    const segments = folderPath.split('/').filter(Boolean)
    if (segments.length > 0) {
      getOrCreateFolder(root, segments)
    }
  }

  for (const note of notes) {
    const segments = note.id.split('/').filter(Boolean)
    if (segments.length === 0) continue

    const pageName = segments[segments.length - 1]!
    const folderSegments = segments.slice(0, -1)
    const parent = folderSegments.length > 0
      ? getOrCreateFolder(root, folderSegments)
      : root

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
