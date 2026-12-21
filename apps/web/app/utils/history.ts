// Note history (card history-4, ADR-036): the answers of `/api/history` and their pure helpers.

import type { RemoteServer } from './remotes'

export interface VersionSummary {
  id: number
  /** Unix seconds. */
  at: number
  author: { name: string } | null
  /** `web`, `agent <token>`, `device <label>`, `outside`, `sync <target>`. */
  via: string
  size: number
  hash: string
  /** `restored <version>` for the result of a restore. */
  label: string | null
}
export interface VersionPage { versions: VersionSummary[], next: number | null }
export type Version = VersionSummary & { note: string, text: string }

/** A remote server older than the version store says nothing: it has no history (ADR-036 § 11). */
export function hasHistory(vault: { server?: RemoteServer } | undefined): boolean {
  return !vault?.server || vault.server.history === true
}

export function parseVia(via: string): { kind: 'web' | 'agent' | 'device' | 'outside' | 'sync', name: string } {
  const space = via.indexOf(' ')
  const head = space < 0 ? via : via.slice(0, space)
  const name = space < 0 ? '' : via.slice(space + 1)
  return head === 'agent' || head === 'device' || head === 'sync' || head === 'outside'
    ? { kind: head, name }
    : { kind: 'web', name: '' }
}

export interface DayGroup {
  /** Local calendar day, `YYYY-MM-DD`. */
  day: string
  relative: 'today' | 'yesterday' | null
  date: Date
  versions: VersionSummary[]
}

function dayKey(date: Date): string {
  const two = (n: number) => String(n).padStart(2, '0')
  return `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())}`
}

/** Versions (newest first) by local day, in their order. */
export function groupByDay(versions: VersionSummary[], now = new Date()): DayGroup[] {
  const today = dayKey(now)
  const yesterday = dayKey(new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1))
  const groups: DayGroup[] = []
  for (const version of versions) {
    const date = new Date(version.at * 1000)
    const day = dayKey(date)
    let group = groups.at(-1)
    if (group?.day !== day) {
      group = { day, date, relative: day === today ? 'today' : day === yesterday ? 'yesterday' : null, versions: [] }
      groups.push(group)
    }
    group.versions.push(version)
  }
  return groups
}

/** Retention choices of Settings → Vault → History, in days; 0 = unlimited. */
export const RETENTION_DAYS = [30, 90, 365, 0] as const

/** A typed custom retention: a whole number of days ≥ 1 the binary takes (u32), else null. */
export function customDays(input: string): number | null {
  const days = Number(input.trim())
  return /^\d+$/.test(input.trim()) && days >= 1 && days <= 0xFFFF_FFFF ? days : null
}
