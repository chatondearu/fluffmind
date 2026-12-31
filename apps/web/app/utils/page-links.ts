// Public read-only links to one HTML page (ADR-033 § Public link, `page_links.rs`): who is
// offered "Share…", and what the dialog sends and lists.

export interface PageLink {
  id: string
  path: string
  /** Unix seconds. */
  createdAt: number
  /** Unix seconds; `null`: until revoked. */
  expiresAt: number | null
  /** False while its creator does not own the vault: it answers 404. */
  active: boolean
}

export type Expiry = 'days' | 'never'

export const DEFAULT_DAYS = 7
export const MAX_DAYS = 30

/**
 * Whether "Share…" is offered: an owner of a local vault (links are made on the server that
 * stores the file, H13a), on an instance that is not open to everyone. Not in the Android app:
 * its server is only reachable from the phone itself.
 */
export function canShare(
  vaults: { id: string, role: string, server?: unknown }[],
  session: { mode: string, lockEditable?: boolean, android?: boolean } | undefined,
  id: string,
): boolean {
  const vault = vaults.find(v => v.id === id)
  if (!vault || vault.role !== 'owner' || vault.server || !session || session.android) return false
  return !(session.mode === 'none' && session.lockEditable === false)
}

/** The `expiry` to send, or `null` when the number of days is not 1 to 30. */
export function expiryValue(expiry: Expiry, days: string): string | null {
  if (expiry === 'never') return 'never'
  const text = days.trim()
  if (!/^\d+$/.test(text)) return null
  const n = Number(text)
  return n >= 1 && n <= MAX_DAYS ? `${n}d` : null
}

/** The links of the open page first, each group newest first (the server's order). */
export function sortLinks(links: PageLink[], path: string): PageLink[] {
  return [...links].sort((a, b) => Number(b.path === path) - Number(a.path === path))
}
