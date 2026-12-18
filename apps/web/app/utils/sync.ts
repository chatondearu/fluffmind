// Sync targets in Settings → Vault → Synchronisation and the sidebar's status (PRD-050 § UI
// sketch, card sync-4): the shapes of `/api/vaults/{vault}/sync/targets` and pure rules.
import { filePath, notePath } from '../composables/useVaultRoute'
import type { ModuleField, ModuleInfo, ModuleValue } from './modules'
import type { Role } from './settings'

export type SyncMode = 'backup' | 'sync'
/** How a target's last run ended (`sync/engine.rs` `Outcome`), `never` before one. */
export type RunStatus = 'never' | 'ok' | 'error' | 'signed-out' | 'forbidden' | 'dry-run' | 'paused'

/** What a dry run or a paused run would do (`engine.rs` `preview`). */
export interface PlanPreview { upload: number, download: number, conflicts: number, deleteRemote: number, deleteLocal: number, renames: number }

export interface RunSummary {
  pushed?: number
  pulled?: number
  deletedRemote?: number
  deletedLocal?: number
  renamed?: number
  conflicts?: number
  skipped?: { path: string, reason: string }[]
  errors?: { path: string, error: string }[]
  plan?: PlanPreview
  planId?: string
  synced?: number
  planChanged?: boolean
}

export interface TargetStatus { status: RunStatus, summary: RunSummary, error?: string, finishedAt?: string }

/** A target as the binary answers it: secrets only say whether they are set. */
export interface SyncTarget {
  id: string
  kind: string
  mode: SyncMode
  interval: number
  /** Stored as `age` ciphertext, `<path>.age` (card sync-5); set when the target is added. */
  encrypt: boolean
  settings: Record<string, unknown>
  secrets: Record<string, { set: boolean }>
  status: TargetStatus
}

/** A conflict copy still in the vault: `path` kept ours, `copy` holds theirs. */
export interface SyncConflict { path: string, copy: string, at: string }

export type Tone = 'ok' | 'warn' | 'error' | 'off'
const RANK: Record<Tone, number> = { off: 0, ok: 1, warn: 2, error: 3 }

/** A status dot's tone (`dot-<tone>`): failures red, waiting or conflicts amber. */
export function targetTone(status: TargetStatus): Tone {
  switch (status.status) {
    case 'never': return 'off'
    case 'ok': return (status.summary.conflicts ?? 0) > 0 ? 'warn' : 'ok'
    case 'dry-run':
    case 'paused': return 'warn'
    default: return 'error'
  }
}

/** The Git snapshot's tone, as the sidebar always showed it; another writer (commits kept here, not pushed) waits for a person. */
export function snapshotTone(snapshot?: { mode: string, status: string }): Tone {
  if (!snapshot || snapshot.mode === 'off') return 'off'
  return ({ 'clean': 'ok', 'pending': 'warn', 'foreign-writer': 'warn', 'diverged': 'error', 'error': 'error' } as Record<string, Tone>)[snapshot.status] ?? 'off'
}

export function worstTone(tones: Tone[]): Tone {
  return tones.reduce<Tone>((worst, tone) => RANK[tone] > RANK[worst] ? tone : worst, 'off')
}

export type SummaryLabel = 'git' | 'attention' | 'waiting' | 'conflicts' | 'synced'

/**
 * The sidebar's one status line over Git and the targets: Git's own words while the vault has
 * no target; else what needs a person first (a failure, a confirm, conflicts), else "Synced".
 */
export function syncSummary(git: Tone, targets: SyncTarget[]): { tone: Tone, label: SummaryLabel, conflicts: number } {
  const conflicts = targets.reduce((n, t) => n + (t.status.summary.conflicts ?? 0), 0)
  const tone = worstTone([git, ...targets.map(t => targetTone(t.status))])
  const status = (s: RunStatus[]) => targets.some(t => s.includes(t.status.status))
  let label: SummaryLabel = 'synced'
  if (!targets.length) label = 'git'
  else if (status(['error', 'signed-out', 'forbidden'])) label = 'attention'
  else if (status(['dry-run', 'paused'])) label = 'waiting'
  else if (conflicts) label = 'conflicts'
  else if (RANK[git] > RANK.ok) label = 'git'
  return { tone, label, conflicts }
}

/**
 * Sync now (PRD-053 R2 a): the sidebar row is a button only while it shows Git's own state
 * (no target summary), Git snapshots are on and the user can write; else it links to Settings.
 */
export function syncNowOn(label: SummaryLabel, snapshot: { mode: string, status: string } | undefined, canWrite: boolean): boolean {
  return label === 'git' && !!snapshot && snapshot.mode !== 'off' && snapshot.status !== 'off' && snapshot.status !== 'unavailable' && canWrite
}

/** The vault's two-way source other than target `except` (B3a: at most one per vault). */
export type TwoWay = { kind: 'github' } | { kind: 'git' } | { kind: 'target', id: string } | null

export function twoWaySource(vault: { git?: string, github: boolean }, targets: SyncTarget[], except?: string): TwoWay {
  if (vault.github) return { kind: 'github' }
  if (vault.git === 'sync') return { kind: 'git' }
  const other = targets.find(t => t.mode === 'sync' && t.id !== except)
  return other ? { kind: 'target', id: other.id } : null
}

/** "+ Add a target"'s kinds: sync modules the instance allows and this vault turned on. */
export function targetKinds(modules: ModuleInfo[], vault: string): ModuleInfo[] {
  return modules.filter(m => m.sync && m.scope === 'vault' && m.instance && m.vaults[vault] === true)
}

/**
 * Who sees and does what on a local vault (`sync/api.rs`): writers and up see status and
 * conflicts, run Sync now (Q6a) and confirm a paused run (Sync1, 2026-12-14); owners configure.
 * A remote vault shows nothing.
 */
export function syncRights(role: Role | undefined, remote: boolean) {
  const see = !remote && (role === 'write' || role === 'owner')
  const owner = see && role === 'owner'
  return { see, run: see, configure: owner, confirm: see }
}

/** The form values of a saved target (never a secret). */
export function targetValues(schema: ModuleField[], settings: Record<string, unknown>): Record<string, ModuleValue> {
  const values: Record<string, ModuleValue> = {}
  for (const field of schema) {
    const value = settings[field.name]
    if (field.type === 'secret' || value === undefined || value === null) continue
    values[field.name] = field.type === 'bool' ? value === true : String(value)
  }
  return values
}

/**
 * A save's `settings` and `secrets` from the form, typed by the schema. An emptied field is left
 * out of a new target and sent as `null` (removed) when `saved` had it; a secret goes only when
 * something was typed (empty keeps the stored one).
 */
export function targetBody(schema: ModuleField[], values: Record<string, ModuleValue>, saved?: Record<string, unknown>) {
  const settings: Record<string, unknown> = {}
  const secrets: Record<string, string> = {}
  for (const field of schema) {
    const value = values[field.name]
    if (field.type === 'secret') {
      if (typeof value === 'string' && value) secrets[field.name] = value
      continue
    }
    // A saved target keeps a field the form never touched (a default must not move its location).
    if (saved && value === undefined) continue
    if (field.type === 'bool') {
      settings[field.name] = value === undefined ? field.default === 'true' : value === true
      continue
    }
    const text = String(value ?? field.default ?? '').trim()
    if (!text) {
      if (saved && field.name in saved) settings[field.name] = null
      continue
    }
    const number = Number(text)
    settings[field.name] = field.type === 'int' && Number.isInteger(number) ? number : text
  }
  return { settings, secrets }
}

/** A new target's id: its kind, then `<kind>-2`, `<kind>-3`, … */
export function newTargetId(kind: string, taken: string[]): string {
  let id = kind
  for (let n = 2; taken.includes(id); n++) id = `${kind}-${n}`
  return id
}

/**
 * Whether an encrypted target may be added (card sync-5): the vault has a key the owner holds.
 * A key created here counts once "I saved this key" is checked, an imported one at once, any
 * other (an earlier visit, a reload) once "I have this key saved elsewhere" is checked.
 */
export function keyReady(key: { recipient: string | null, secret: string, saved: boolean, imported: boolean, held: boolean }): boolean {
  if (!key.recipient)
    return false
  if (key.secret)
    return key.saved
  return key.imported || key.held
}

/** Where a vault file opens: a Markdown note's page, else the media page. */
export function vaultFileLink(vault: string, path: string): string {
  return /\.md$/i.test(path) ? notePath(vault, path.replace(/\.md$/i, '')) : filePath(vault, path)
}
