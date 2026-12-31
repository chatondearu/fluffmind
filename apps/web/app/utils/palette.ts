// Pure helpers of the command palette and quick switcher (PRD-044 UI-4, prototype
// paletteItems / commands): which commands a session gets, and the result list of a query.

import type { AttachmentEntry } from './attachments'
import { groupVaults, type RemoteServer, type RemoteStatus } from './remotes'
import type { Template } from './templates'

/** `GET /api/search` hit: `snippet` when only the body matched. */
export interface SearchHit { id: string, title: string, snippet?: string }

/**
 * all: `⌘K` (notes, tags, commands; `>` = commands only) · notes: `⌘O` and "Open a note to
 * the right…" · link: the `[[` picker · vaults: "Switch vault…" · folder: "Move to…" (PRD-047)
 * · template: "New note from template…" (PRD-049) · file: the editor's `/embed` (PRD-048 § 6).
 */
export type PaletteMode = 'all' | 'notes' | 'link' | 'vaults' | 'folder' | 'template' | 'file'

export const COMMAND_IDS = [
  'newNote',
  'today',
  'toggleMarkdown',
  'history',
  'trash',
  'graph',
  'switchVault',
  'toggleTheme',
  'toggleRail',
  'openRight',
  'snapshot',
  'settings',
  'addVault',
  'lock',
  'invite',
] as const
export type CommandId = typeof COMMAND_IDS[number]

/** The commands of a session, in the prototype's order. */
export function availableCommands(session: { readOnly: boolean, lockable: boolean, team: boolean, admin: boolean, canAddVault: boolean, history?: boolean, trash?: boolean, git?: boolean }): CommandId[] {
  return COMMAND_IDS.filter((id) => {
    switch (id) {
      // "Snapshot now": not on a phone's own vault (`showsGit`).
      case 'snapshot': return session.git !== false
      // "Recently deleted": a vault with a version store (card history-5).
      case 'trash': return session.trash === true
      // "Show history": a note is open on a vault with a version store (card history-4).
      case 'history': return session.history === true
      case 'newNote': return !session.readOnly
      case 'addVault': return session.canAddVault
      case 'lock': return session.lockable
      case 'invite': return session.team && session.admin
      default: return true
    }
  })
}

export type PaletteGroup = 'recent' | 'notes' | 'attachments' | 'tags' | 'commands' | 'create' | 'vaults' | 'folders' | 'templates'

export type PaletteItem
  = | { kind: 'note', group: 'recent' | 'notes', id: string, label: string, board: boolean, snippet?: string }
    | { kind: 'folder', group: 'folders', path: string, label: string, root: boolean }
    | { kind: 'attachment', group: 'attachments', path: string, label: string }
    | { kind: 'template', group: 'templates', path: string, label: string }
    | { kind: 'tag', group: 'tags', tag: string, count: number }
    | { kind: 'command', group: 'commands', command: CommandId, label: string, icon: string, hint?: string }
    | { kind: 'create', group: 'create', title: string }
    | { kind: 'vault', group: 'vaults', vault: string, label: string, server?: RemoteServer, status?: RemoteStatus }

export interface PaletteInput {
  mode: PaletteMode
  query: string
  notes: { id: string, title: string, board: boolean }[]
  /** The server's answer for `query` (title/id hits, then body hits with a snippet). */
  hits: SearchHit[]
  /** Note ids, most recent first. */
  recent: string[]
  tags: [string, number][]
  commands: { id: CommandId, label: string, icon: string, hint?: string }[]
  /** This computer's vaults, then each remote server's (RS5), as `GET /api/vaults` lists them. */
  vaults: { id: string, name: string, server?: RemoteServer, status?: RemoteStatus }[]
  /**
   * The vault's files (the cached `GET /api/attachments`): the link picker's "Attachments", given
   * only when its requester can link a file (`[[` in a line, not a note link block).
   */
  attachments?: AttachmentEntry[]
  /** `file` mode: the note's folder ('' = the vault root), whose files come first. */
  near?: string
  /** `template` mode: the vault's templates (`templatesOf`), once fetched. */
  templates?: Template[]
  /** `folder` mode: the vault's folders (`folderPaths`), the item that moves, and the vault's
   * content roots (`roots`: the first is "Vault root", PRD-047 Q4) with that label. */
  folders?: string[]
  moving?: { path: string, folder: boolean }
  roots?: string[]
  rootLabel?: string
}

/** Every folder of a vault, by path: the explicit ones and those holding a note. */
export function folderPaths(noteIds: string[], folders: string[] = []): string[] {
  const all = new Set(folders.filter(Boolean))
  for (const id of noteIds) {
    const parts = id.split('/')
    for (let i = 1; i < parts.length; i++) all.add(parts.slice(0, i).join('/'))
  }
  return [...all].sort((a, b) => a.localeCompare(b))
}

/** The folder a note or folder sits in ('' = the vault root). */
export function parentFolder(path: string): string {
  const i = path.lastIndexOf('/')
  return i < 0 ? '' : path.slice(0, i)
}

/**
 * Whether folder `target` ('' = the vault root) can take `moving`: inside a content root when the
 * vault has some (`roots`), never where the item already is, the item itself, or a folder inside
 * it (ADR-028 § 6: into-itself). Move to… offers these folders; the tree's drop accepts only them.
 */
export function moveTarget(target: string, moving?: { path: string, folder: boolean }, roots: string[] = []): boolean {
  if (roots.length && !roots.some(r => target === r || target.startsWith(`${r}/`))) return false
  return !moving || (target !== parentFolder(moving.path)
    && !(moving.folder && (target === moving.path || target.startsWith(`${moving.path}/`))))
}

/**
 * "Move to…" targets: "Vault root" (the first content root when the vault has some), then each
 * folder by path (`moveTarget`), matched on its path; with content roots, the other roots by
 * their own path.
 */
function folderItems(input: PaletteInput, q: string): PaletteItem[] {
  const roots = input.roots ?? []
  const root = roots[0] ?? ''
  const allowed = (path: string) => moveTarget(path, input.moving, roots)
  const items: PaletteItem[] = []
  if (allowed(root) && (input.rootLabel ?? '').toLowerCase().includes(q))
    items.push({ kind: 'folder', group: 'folders', path: root, label: input.rootLabel ?? '', root: true })
  for (const path of input.folders ?? []) {
    if (path === root) continue
    if (allowed(path) && path.toLowerCase().includes(q))
      items.push({ kind: 'folder', group: 'folders', path, label: path, root: false })
  }
  return items.slice(0, 50)
}

/** `q`'s characters appear in `text` in order (`diag` finds `assets/diagram.png`). */
export function fuzzyMatch(q: string, text: string): boolean {
  let at = 0
  for (const char of text) {
    if (at < q.length && char === q[at]) at++
  }
  return at === q.length
}

/**
 * `/embed`'s files (decision 6): those of the note's folder and its `attachments/` first, then
 * the rest, each by path; fuzzy on the path (the name included).
 */
function fileItems(input: PaletteInput, q: string): PaletteItem[] {
  const near = input.near ?? ''
  const close = (path: string) => {
    const dir = parentFolder(path)
    return dir === near || dir === (near ? `${near}/attachments` : 'attachments')
  }
  return (input.attachments ?? [])
    .filter(a => fuzzyMatch(q, a.path.toLowerCase()))
    .sort((a, b) => Number(close(b.path)) - Number(close(a.path)) || a.path.localeCompare(b.path))
    .slice(0, 50)
    .map((a): PaletteItem => ({ kind: 'attachment', group: 'attachments', path: a.path, label: a.path.slice(a.path.lastIndexOf('/') + 1) }))
}

/** Rows under one heading: the group, and a vault's server (RS5: one heading per server). */
export function groupKey(item: PaletteItem): string {
  return item.kind === 'vault' && item.server ? `vaults:${item.server.id}` : item.group
}

export function paletteItems(input: PaletteInput): PaletteItem[] {
  const raw = input.query.trim()
  const q = raw.toLowerCase()
  if (input.mode === 'vaults') {
    return groupVaults(input.vaults).flatMap(g => g.vaults)
      .filter(v => v.name.toLowerCase().includes(q) || !!v.server?.name.toLowerCase().includes(q))
      .map(v => ({ kind: 'vault', group: 'vaults', vault: v.id, label: v.name, ...(v.server ? { server: v.server, status: v.status } : {}) }))
  }
  if (input.mode === 'folder') return folderItems(input, q)
  if (input.mode === 'file') return fileItems(input, q)
  if (input.mode === 'template') {
    return (input.templates ?? []).filter(t => t.path.toLowerCase().includes(q))
      .map(t => ({ kind: 'template', group: 'templates', path: t.path, label: t.name }))
  }
  const byId = new Map(input.notes.map(n => [n.id, n]))
  const note = (group: 'recent' | 'notes', id: string, snippet?: string): PaletteItem | null => {
    const n = byId.get(id)
    return n ? { kind: 'note', group, id, label: n.title, board: n.board, ...(snippet ? { snippet } : {}) } : null
  }
  const recent = (limit: number) => input.recent.filter(id => byId.has(id)).slice(0, limit)
    .map(id => note('recent', id)!)
  // Title and path matches show at once; the server adds the body matches when it answers.
  const matches = (limit: number) => {
    const local = input.notes.filter(n => `${n.title} ${n.id}`.toLowerCase().includes(q)).map(n => n.id)
    const seen = new Set(local)
    const items = [
      ...local.map(id => note('notes', id)),
      ...input.hits.filter(h => !seen.has(h.id)).map(h => note('notes', h.id, h.snippet)),
    ]
    return items.filter((i): i is PaletteItem => !!i).slice(0, limit)
  }

  if (input.mode === 'notes' || input.mode === 'link') {
    if (!q) {
      const list = recent(10)
      return list.length ? list : input.notes.slice(0, 10).map(n => note('recent', n.id)!)
    }
    const items = matches(10)
    if (input.mode === 'notes' && !input.notes.some(n => n.title.toLowerCase() === q))
      items.push({ kind: 'create', group: 'create', title: raw })
    // The link picker: vault files after the notes (PRD-046 § 6), matched on their path.
    if (input.mode === 'link') {
      items.push(...(input.attachments ?? []).filter(a => a.path.toLowerCase().includes(q)).slice(0, 5)
        .map((a): PaletteItem => ({ kind: 'attachment', group: 'attachments', path: a.path, label: a.path.slice(a.path.lastIndexOf('/') + 1) })))
    }
    return items
  }

  const command = (c: PaletteInput['commands'][number]): PaletteItem => ({ kind: 'command', group: 'commands', command: c.id, label: c.label, icon: c.icon, ...(c.hint ? { hint: c.hint } : {}) })
  if (q.startsWith('>')) {
    const cq = q.slice(1).trim()
    return input.commands.filter(c => c.label.toLowerCase().includes(cq)).map(command)
  }
  if (!q)
    return [...recent(5), ...input.commands.slice(0, 6).map(command)]
  const tag = q.replace(/^#/, '')
  return [
    ...matches(8),
    ...input.tags.filter(([t]) => t.toLowerCase().includes(tag)).slice(0, 4)
      .map(([t, count]): PaletteItem => ({ kind: 'tag', group: 'tags', tag: t, count })),
    ...input.commands.filter(c => c.label.toLowerCase().includes(q)).slice(0, 5).map(command),
  ]
}

/** Recently shown notes of a vault, most recent first (at most 20). */
export function pushRecent(recent: string[], id: string): string[] {
  return [id, ...recent.filter(r => r !== id)].slice(0, 20)
}
