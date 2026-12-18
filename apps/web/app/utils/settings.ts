// Pure helpers of the settings page (PRD-044 UI-9): dates, devices, filters, vault picks.

/** R5a answers (`/api/admin/users`, `/api/admin/teams`, `/api/vaults/{vault}/grants`). */
export interface TeamUser { id: number, email: string, name: string, admin: boolean, disabled: boolean }
export interface Team { id: number, name: string, members: number[] }
export type Role = 'read' | 'write' | 'owner'
export interface Grants {
  users: { id: number, email: string, name: string, role: Role }[]
  teams: { id: number, name: string, role: Role }[]
}

/** `GET /api/account/git-identity` (PRD-053 Q1): `name` / `email` are empty without one. */
export interface GitIdentity {
  name: string
  email: string
  pseudonym: { name: string, email: string }
  /** Solo owner: vaults whose repository's own identity is used instead of the pseudonym. */
  repositories: { vault: string, name: string, email: string }[]
}

/**
 * The binary's rules for the commit identity (`snapshot/identity.rs` `profile_input`), so the
 * form can say which field is wrong. Both empty clears it.
 */
export function identityErrors(name: string, email: string): { name: boolean, email: boolean } {
  // Before trimming: a pasted newline is refused too.
  // eslint-disable-next-line no-control-regex
  const forbidden = /[\u0000-\u001F\u007F-\u009F<>]/
  const bad = { name: forbidden.test(name), email: forbidden.test(email) }
  const [n, e] = [name.trim(), email.trim()]
  if (!n && !e) return bad
  return {
    name: bad.name || [...n].length > 100 || !/[\p{L}\p{N}]/u.test(n),
    email: bad.email || e.length > 254 || !/^[^@\s]+@[^@\s]+$/.test(e),
  }
}

/** A time from the binary: unix seconds (R5a invitations) or an ISO string (R6 tokens). */
export function toMillis(value: string | number | null | undefined): number | null {
  if (value === null || value === undefined || value === '') return null
  if (typeof value === 'number') return value * 1000
  const ms = Date.parse(value)
  return Number.isNaN(ms) ? null : ms
}

export type Span = { unit: 'now' } | { unit: 'min' | 'h' | 'd', n: number }

/** The distance between two times in the prototype's words: now, 5 min, 3 h, 6 d. */
export function span(from: number, to: number): Span {
  const seconds = Math.abs(to - from) / 1000
  if (seconds < 60) return { unit: 'now' }
  if (seconds < 3600) return { unit: 'min', n: Math.round(seconds / 60) }
  if (seconds < 86400) return { unit: 'h', n: Math.round(seconds / 3600) }
  return { unit: 'd', n: Math.round(seconds / 86400) }
}

/** `2026-11-30` (the prototype's "Created" column), in UTC like the binary's dates. */
export function isoDay(ms: number): string {
  return new Date(ms).toISOString().slice(0, 10)
}

/** Browser and system named by a User-Agent ("Firefox", "Linux"), null when unknown. */
export function device(userAgent: string | null | undefined): { browser: string | null, os: string | null } {
  const ua = userAgent ?? ''
  const browser = /Edg\//.test(ua)
    ? 'Edge'
    : /Firefox\//.test(ua)
      ? 'Firefox'
      : /Chrome\/|CriOS\//.test(ua)
        ? 'Chrome'
        : /Safari\//.test(ua) ? 'Safari' : null
  const os = /Windows/.test(ua)
    ? 'Windows'
    : /Android/.test(ua)
      ? 'Android'
      : /iPhone|iPad/.test(ua)
        ? 'iOS'
        : /Mac OS X|Macintosh/.test(ua)
          ? 'macOS'
          : /CrOS/.test(ua) ? 'ChromeOS' : /Linux/.test(ua) ? 'Linux' : null
  return { browser, os }
}

/** People whose name or email holds the filter (case-insensitive). */
export function filterPeople<T extends { name: string, email: string }>(people: T[], filter: string): T[] {
  const q = filter.trim().toLowerCase()
  if (!q) return people
  return people.filter(p => p.name.toLowerCase().includes(q) || p.email.toLowerCase().includes(q))
}

/** "foam, docs" → ["foam", "docs"]; empty = the whole vault. */
export function parseRoots(text: string): string[] {
  return text.split(',').map(r => r.trim()).filter(Boolean)
}

/** The vault settings open on: the first candidate the session can see, else its first vault. */
export function pickVault(ids: string[], candidates: (string | null | undefined)[]): string | null {
  return candidates.find((c): c is string => !!c && ids.includes(c)) ?? ids[0] ?? null
}

/** The vaults (in list order) whose grants name the team. */
export function vaultsOfTeam(team: number, grants: Record<string, { teams: { id: number }[] }>, order: string[]): string[] {
  return order.filter(v => grants[v]?.teams.some(t => t.id === team))
}

/** `GET /api/system/agent-service` (card A5). */
export interface AgentService {
  on: boolean
  managedBy: 'fluffmind' | 'homebrew' | null
  state: 'running' | 'stopped' | 'broken'
  binary: string | null
  homebrew: boolean
}

/** The `settings.agents.service.*` help key of a status: its state and who runs it. */
export function serviceHelp(s: AgentService): string {
  if (s.managedBy === 'homebrew') return 'homebrew'
  if (!s.on) return 'off'
  if (s.homebrew) return 'both'
  if (s.state === 'broken') return s.binary ? 'broken' : 'unreadable'
  return s.state
}

/** `GET /api/system/cli-path` (card A8): the `fluffmind` command on PATH. */
export interface CliPath {
  installed: boolean
  /** What Remove takes back: the link this app made (the PATH entry on Windows). */
  removable: boolean
  /** A file there that is not this app's link: never replaced. */
  taken: boolean
  /** The link (macOS, Linux) or the folder added to PATH (Windows). */
  path: string
  onPath: boolean
  /** One line per shell family that puts the link's folder on PATH, when the app's PATH lacks it. */
  lines: { shell: string, line: string }[] | null
}

/** The `settings.agents.cli.*` message of a refusal `reason`, else `null`. */
export function cliRefusal(reason: string | undefined): string | null {
  const keys: Record<string, string> = { 'exists': 'exists', 'temporary': 'temporary', 'not-ours': 'notOurs', 'path-too-long': 'pathTooLong' }
  return reason && keys[reason] ? `settings.agents.cli.${keys[reason]}` : null
}

/** The `settings.agents.cli.*` help key of a status. */
export function cliHelp(s: CliPath): 'installed' | 'linked' | 'taken' | 'off' {
  if (s.installed) return s.onPath ? 'installed' : 'linked'
  return s.taken ? 'taken' : 'off'
}

/**
 * After the switch, the server that answers the next status call (card A5): `done` once the
 * one asked for answers (the service on, this app off), `failed` when on came back off (the
 * service did not start), else `wait` (nobody answers during the handover: `null`).
 */
export function serviceSettled(on: boolean, now: AgentService | null): 'done' | 'failed' | 'wait' {
  if (!now) return 'wait'
  if (!on) return now.on ? 'wait' : 'done'
  if (!now.on) return 'failed'
  return now.state === 'stopped' ? 'wait' : 'done'
}
