// The file tree's row menu (PRD-047 § 6, card M2): which items a row gets, and how a move's
// answer or refusal reads. One list for the right-click menu, the row's `⋯` and a long press.

import type { RemoteServer, RemoteStatus } from './remotes'

/** What the row menus may do on a vault. */
export interface VaultRights {
  /** New here, Delete: a writer, on a local vault or a remote one that answers. */
  write: boolean
  /** Move to…, Rename (and M3's drag): also a remote whose moves rewrite links (owner Q1). */
  move: boolean
  /**
   * Upload, move, rename, delete and drag of an attachment file (MR2): a writer, on a local vault
   * or a remote one whose server takes attachment writes (`attachmentWrites`, else its relay
   * answers 405: C2.2).
   */
  files: boolean
}

export function vaultRights(vault: { role: 'read' | 'write' | 'owner', server?: RemoteServer, status?: RemoteStatus }): VaultRights {
  const write = vault.role !== 'read' && (!vault.server || vault.status === 'online')
  return {
    write,
    move: write && (!vault.server || vault.server.relink === true),
    files: write && (!vault.server || vault.server.attachmentWrites === true),
  }
}

/**
 * The rights on vault `id` of the session's list: a vault not (yet) in it is read-only once the
 * list is known, writable while it is still empty (as `useVaults().current`).
 */
export function rightsIn(vaults: (Parameters<typeof vaultRights>[0] & { id: string })[], id: string): VaultRights {
  return vaultRights(vaults.find(v => v.id === id) ?? { role: vaults.length ? 'read' : 'write' })
}

export type RowAction
  = | 'attach' | 'newTab' | 'split' | 'copyLink' | 'markdown' | 'history' | 'pin' | 'unpin' | 'openFile'
    | 'newNote' | 'newFromTemplate' | 'newFolder' | 'move' | 'rename' | 'delete' | 'separator'

/** A file name's stem and its fixed extension (`a.tar.png` → `a.tar` + `.png`); no dot: no extension. */
export function splitFileName(name: string): { stem: string, ext: string } {
  const dot = name.lastIndexOf('.')
  return dot <= 0 ? { stem: name, ext: '' } : { stem: name.slice(0, dot), ext: name.slice(dot) }
}

/** A file renamed to `stem` in its folder: the extension is kept as it is (decision 3, MR2). */
export function renamedFilePath(path: string, stem: string): string {
  const slash = path.lastIndexOf('/')
  return `${path.slice(0, slash + 1)}${stem}${splitFileName(path.slice(slash + 1)).ext}`
}

/** The width under which the shell hides the split (768px, DESIGN.md § Responsive). */
export const NARROW_QUERY = '(max-width: 47.99rem)'

/**
 * Where "Open to the right" and Alt-click open: in place (as a plain click) when the split would
 * be hidden (`narrow`) or there is no note on the left (media-6 C1.1), else the right pane.
 */
export function splitOpens(narrow: boolean, noteOnLeft: boolean): 'here' | 'right' {
  return narrow || !noteOnLeft ? 'here' : 'right'
}

/** A row's items in order (D1a); a folder row of a reader has none, so no menu. */
export function rowMenu(kind: 'note' | 'folder' | 'root' | 'file', rights: VaultRights, opts: { pinned?: boolean, attach?: boolean, history?: boolean } = {}): RowAction[] {
  // The tree header's "+": new items at the vault root only.
  if (kind === 'root') return rights.write ? ['newNote', 'newFolder', 'newFromTemplate'] : []
  // An attachment file: Open, Open to the right (media-6) and Copy link for anyone, the writes
  // where the relay allows them.
  if (kind === 'file') return ['openFile', 'split', 'copyLink', ...(rights.files ? ['separator' as const, 'move' as const, 'rename' as const, 'delete' as const] : [])]
  const writing: RowAction[] = rights.move ? ['move', 'rename', 'delete'] : ['delete']
  if (kind === 'folder') return rights.write ? ['newNote', 'newFromTemplate', 'newFolder', 'separator', ...writing] : []
  return [
    ...(opts.attach ? ['attach' as const] : []),
    'newTab',
    'split',
    'copyLink',
    'markdown',
    ...(opts.history ? ['history' as const] : []),
    opts.pinned ? 'unpin' : 'pin',
    ...(rights.write ? ['separator' as const, ...writing] : []),
  ]
}

/** `links` of a move's answer (ADR-028 § 1): ids after the move. */
export interface LinksReport { notes: number, links: number, skipped: { id: string, reason: string }[] }

/** Why the binary left a note's links as they were (root `AGENTS.md` § link rewrite). */
export const SKIP_REASONS = [
  'not-utf8',
  'bad-frontmatter',
  'frontmatter-style',
  'wikilink-chars',
  'lost-item',
  'unread-link',
  'overlap',
  'read-back',
  'too-large',
  'symlink',
  'unreadable',
  'changed',
] as const

/** Why the binary refused a move, rename or delete (ADR-028 § 6). */
export const REFUSALS = ['exists', 'into-itself', 'hidden', 'symlink', 'too-large', 'too-slow', 'move-failed', 'gone', 'unknown-files', 'extension'] as const

type T = (key: string, params?: Record<string, unknown>, plural?: number) => string

/** How many skipped notes are named in the toast; the others are counted. */
const NAMED = 3

/**
 * The toast and live region after a move: where it went, the links it rewrote (collateral ones
 * included, owner Q5), and the notes it left, named with why.
 */
export function moveSummary(folder: string, links: LinksReport | undefined, t: T): string {
  const parts = [t('tree.moved', { folder })]
  if (links && links.notes > 0)
    parts.push(t('tree.linksUpdated', { links: t('tree.links', { n: links.links }, links.links), notes: t('tree.notes', { n: links.notes }, links.notes) }))
  const skipped = links?.skipped ?? []
  if (skipped.length) {
    const named = skipped.slice(0, NAMED).map(s => t('tree.skippedNote', {
      name: s.id.split('/').pop(),
      reason: (SKIP_REASONS as readonly string[]).includes(s.reason) ? t(`tree.skipped.${s.reason}`) : s.reason,
    }))
    const more = skipped.length - named.length
    parts.push(t('tree.notUpdated', {
      notes: t('tree.notes', { n: skipped.length }, skipped.length),
      list: more > 0 ? `${named.join(', ')}, ${t('tree.more', { n: more })}` : named.join(', '),
    }))
  }
  return parts.join(' ')
}

/**
 * A refused move, rename or delete as a sentence (`name`: the item, `folder`: where it was
 * going), or null when the binary gave no `reason` it names.
 */
export function refusal(error: unknown, t: T, params: { name: string, folder: string }): string | null {
  const reason = (error as { data?: { reason?: unknown } } | null)?.data?.reason
  return typeof reason === 'string' && (REFUSALS as readonly string[]).includes(reason)
    ? t(`tree.refused.${reason}`, params)
    : null
}
