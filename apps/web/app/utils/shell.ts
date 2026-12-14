// Pure helpers of the app shell (PRD-044 UI-3): tags, default note, wikilinks, tabs.
import { isKanbanBoard } from '@fluffmind/kanban'

import type { NoteSummary, ResolvedLink } from './vault-types'

/** `GET /api/notes/<id>`: the note, its links and its backlinks. */
export interface NoteDetail {
  /**
   * `contentHash`: sha256 of the file as read, named by the editor's first save.
   * `frontmatterText`: the frontmatter as written, fences included (`''`: none); absent from
   * an older remote server, whose Markdown mode then saves the properties.
   */
  note: { id: string, title: string, frontmatter: Record<string, unknown>, content: string, contentHash?: string, frontmatterText?: string }
  links: ResolvedLink[]
  backlinks: NoteSummary[]
}

export const TAG_COLORS = ['gray', 'orange', 'yellow', 'green', 'blue', 'purple', 'pink', 'red'] as const
export type TagColor = typeof TAG_COLORS[number]

/** A stable colour per name (tags, vault avatars), the prototype's hash. */
export function tagColor(name: string): TagColor {
  let h = 0
  for (const c of name) h = (h * 31 + c.charCodeAt(0)) >>> 0
  return TAG_COLORS[h % TAG_COLORS.length]!
}

type Tagged = Pick<NoteSummary, 'frontmatter' | 'tags'>

/** Frontmatter `tags` (a list or one value), then the body's `#tags`; case kept, no repeat. */
export function noteTags(note: Tagged): string[] {
  const tags = (note.frontmatter as { tags?: unknown } | null)?.tags
  const list = Array.isArray(tags) ? tags : tags == null ? [] : [tags]
  return [...new Set([...list, ...(note.tags ?? [])].map(t => String(t).trim()).filter(Boolean))]
}

/** `[tag, count]`, most used first, then by name. */
export function vaultTags(notes: Tagged[]): [string, number][] {
  const count = new Map<string, number>()
  for (const note of notes) {
    for (const tag of noteTags(note)) count.set(tag, (count.get(tag) ?? 0) + 1)
  }
  return [...count].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
}

export function isBoard(note: Pick<NoteSummary, 'frontmatter'> | undefined): boolean {
  return !!note && isKanbanBoard(note.frontmatter as Record<string, unknown>)
}

/** The note a vault opens on: the last one (if it still exists), else its index, else the first. */
export function defaultNoteId(ids: string[], last?: string | null): string | null {
  if (last && ids.includes(last)) return last
  if (ids.includes('index')) return 'index'
  const depth = (id: string) => id.split('/').length
  const index = ids.filter(id => id.endsWith('/index')).sort((a, b) => depth(a) - depth(b) || a.localeCompare(b))[0]
  return index ?? [...ids].sort()[0] ?? null
}

/**
 * The note a wikilink target names: cut at the first `|` (an alias), then the first `#`
 * (`n#Heading`, `n#^block` name `n`), trimmed.
 */
export function wikilinkNote(target: string): string {
  return target.split('|')[0]!.split('#')[0]!.trim()
}

/** A target that already names a path (`folder/note`, `./note`, `../note`): a click creates nothing. */
export function wikilinkHasPath(target: string): boolean {
  return wikilinkNote(target).includes('/')
}

/** `a/./b/../c` → `a/c`; null when `..` climbs above the vault root (the same rule as `relink.rs`). */
function normalizeNotePath(path: string): string | null {
  const out: string[] = []
  for (const segment of path.split('/')) {
    if (segment === '' || segment === '.') continue
    if (segment !== '..') out.push(segment)
    else if (!out.pop()) return null
  }
  return out.join('/')
}

function isRelativeTarget(target: string): boolean {
  return target.startsWith('./') || target.startsWith('../')
}

/** `id` ends with `target` on a `/` boundary, any case. */
function endsWithSegment(id: string, target: string): boolean {
  const lower = id.toLowerCase()
  const needle = target.toLowerCase()
  const at = lower.length - needle.length - 1
  return at >= 0 && lower[at] === '/' && lower.endsWith(needle)
}

/**
 * A wikilink target → note id, from the linking note `from` (its folder; omit it at the vault root).
 * Order: the id, then a `./` or `../` path (unresolved above the vault root), then the one note
 * whose path ends with the target, then a file name or title (any case; the first of several).
 * Several suffix matches stay unresolved.
 */
export function resolveWikilink(target: string, notes: Pick<NoteSummary, 'id' | 'title'>[], from?: string): string | null {
  const t = wikilinkNote(target).replace(/\.md$/i, '')
  if (!t) return null
  if (notes.some(n => n.id === t)) return t
  const holder = from ?? ''
  if (isRelativeTarget(t)) {
    const slash = holder.lastIndexOf('/')
    const folder = slash === -1 ? '' : holder.slice(0, slash)
    const path = normalizeNotePath(folder ? `${folder}/${t}` : t)
    if (path == null) return null
    const exact = notes.find(n => n.id === path)
    if (exact) return exact.id
    const lower = path.toLowerCase()
    const hits = notes.filter(n => n.id.toLowerCase() === lower)
    return hits.length === 1 ? hits[0]!.id : null
  }
  if (t.includes('/')) {
    const hits = notes.filter(n => endsWithSegment(n.id, t))
    if (hits.length === 1) return hits[0]!.id
    if (hits.length > 1) return null
  }
  const lower = t.toLowerCase()
  return notes.find(n => n.id.split('/').pop()!.toLowerCase() === lower || n.title.toLowerCase() === lower)?.id ?? null
}

/**
 * Whether the other pane shows a note of `vault`: pane 0 is the route's (`left`, its vault),
 * pane 1 the split (`splitVault`, `split`).
 */
export function otherPaneInVault(vault: string, pane: 0 | 1, left: string | null, splitVault: string | null, split: string | null): boolean {
  return pane === 0 ? splitVault === vault && !!split : left === vault
}

export interface Tabs { list: string[], active: number }

/**
 * Shows `id` in the tab strip: its tab when open, else a new tab (`newTab`, or no tab yet),
 * else it replaces the current tab (Obsidian).
 */
export function openTab(tabs: Tabs, id: string, newTab: boolean): Tabs {
  const i = tabs.list.indexOf(id)
  if (i >= 0) return { list: tabs.list, active: i }
  if (newTab || !tabs.list.length) return { list: [...tabs.list, id], active: tabs.list.length }
  const list = [...tabs.list]
  list[Math.min(tabs.active, list.length - 1)] = id
  return { list, active: Math.min(tabs.active, list.length - 1) }
}

export function closeTab(tabs: Tabs, i: number): Tabs {
  const list = tabs.list.filter((_, j) => j !== i)
  const active = tabs.active >= i ? Math.max(0, tabs.active - 1) : tabs.active
  return { list, active: Math.min(active, Math.max(0, list.length - 1)) }
}

/** A note gone (deleted) or moved (`to`): its tabs follow. */
export function renameTab(tabs: Tabs, from: string, to: string | null): Tabs {
  const i = tabs.list.indexOf(from)
  if (i < 0) return tabs
  if (to === null) return closeTab(tabs, i)
  const list = [...tabs.list]
  list[i] = to
  return { list, active: tabs.active }
}

/** Whether note `id` moved with item `from`: the note itself, or a note under the folder. */
export function movesWith(id: string, from: string, folder: boolean): boolean {
  return folder ? id.startsWith(`${from}/`) : id === from
}

/** Where note `id` (`movesWith` the item) is once `from` is `to`. */
export function movedTo(id: string, from: string, to: string): string {
  return to + id.slice(from.length)
}

/** A note or folder moved (`to`) or deleted (`null`): the tabs of every note in it follow. */
export function moveTabs(tabs: Tabs, from: string, to: string | null, folder: boolean): Tabs {
  return tabs.list.filter(id => movesWith(id, from, folder))
    .reduce((next, id) => renameTab(next, id, to === null ? null : movedTo(id, from, to)), tabs)
}
