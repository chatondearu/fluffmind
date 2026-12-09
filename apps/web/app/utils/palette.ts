// Pure helpers of the command palette and quick switcher (PRD-044 UI-4, prototype
// paletteItems / commands): which commands a session gets, and the result list of a query.

import { attachmentLinkText, type AttachmentEntry } from './attachments'
import { groupVaults, type RemoteServer, type RemoteStatus } from './remotes'

/** `GET /api/search` hit: `snippet` when only the body matched. */
export interface SearchHit { id: string, title: string, snippet?: string }

/**
 * all: `⌘K` (notes, tags, commands; `>` = commands only) · notes: `⌘O` and "Open a note to
 * the right…" · link: the `[[` picker · vaults: "Switch vault…".
 */
export type PaletteMode = 'all' | 'notes' | 'link' | 'vaults'

export const COMMAND_IDS = [
  'newNote',
  'today',
  'toggleMarkdown',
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
export function availableCommands(session: { readOnly: boolean, lockable: boolean, team: boolean, admin: boolean, canAddVault: boolean }): CommandId[] {
  return COMMAND_IDS.filter((id) => {
    switch (id) {
      case 'newNote': return !session.readOnly
      case 'addVault': return session.canAddVault
      case 'lock': return session.lockable
      case 'invite': return session.team && session.admin
      default: return true
    }
  })
}

export type PaletteGroup = 'recent' | 'notes' | 'attachments' | 'tags' | 'commands' | 'create' | 'vaults'

export type PaletteItem
  = | { kind: 'note', group: 'recent' | 'notes', id: string, label: string, board: boolean, snippet?: string }
    /** `insert`: what the `[[` picker writes between the brackets (`attachmentLinkText`). */
    | { kind: 'attachment', group: 'attachments', path: string, label: string, insert: string }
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
  /** The vault's files (the cached `GET /api/attachments`): the link picker's "Attachments". */
  attachments?: AttachmentEntry[]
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
      const files = input.attachments ?? []
      items.push(...files.filter(a => a.path.toLowerCase().includes(q)).slice(0, 5)
        .map((a): PaletteItem => ({ kind: 'attachment', group: 'attachments', path: a.path, label: a.path.slice(a.path.lastIndexOf('/') + 1), insert: attachmentLinkText(a.path, files) })))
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
