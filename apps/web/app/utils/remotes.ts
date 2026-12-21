// Remote servers in the app (PRD-045, RS5): the switcher's groups, status dots, and how the
// SPA reads the local binary's answers about a remote (ADR-025 § 7).

export type RemoteStatus = 'online' | 'offline' | 'signed-out' | 'incompatible'
/**
 * `relink`: its moves rewrite links (its `/health`, PRD-047 Q1); `attachmentWrites`: it takes
 * attachment uploads, moves and deletes through this app (ADR-026 § 8).
 */
export interface RemoteServer { id: string, name: string, origin?: string, relink?: boolean, attachmentWrites?: boolean, history?: boolean }

export interface VaultGroup<V> {
  /** `null`: this computer's vaults. */
  server: RemoteServer | null
  status?: RemoteStatus
  vaults: V[]
}

/** This computer's vaults first, then one group per server, each in list order. */
export function groupVaults<V extends { id: string, server?: RemoteServer, status?: RemoteStatus }>(vaults: V[]): VaultGroup<V>[] {
  const local: VaultGroup<V> = { server: null, vaults: [] }
  const remote = new Map<string, VaultGroup<V>>()
  for (const v of vaults) {
    if (!v.server) {
      local.vaults.push(v)
      continue
    }
    let group = remote.get(v.server.id)
    if (!group) {
      group = { server: v.server, status: v.status, vaults: [] }
      remote.set(v.server.id, group)
    }
    group.vaults.push(v)
  }
  return [local, ...remote.values()].filter(g => g.vaults.length)
}

/** The status dot (shell.css), never the only cue: its label goes next to it. */
export function statusDot(status: RemoteStatus | undefined): string {
  switch (status) {
    case 'online': return 'dot-ok'
    case 'signed-out': return 'dot-warn'
    case 'incompatible': return 'dot-error'
    default: return 'dot-off'
  }
}

/** The i18n key of a status (`remotes.status.*`). */
export function statusKey(status: RemoteStatus | undefined): string {
  return `remotes.status.${status ?? 'offline'}`
}

export type UnavailableReason = 'offline' | 'signed-out' | 'incompatible' | 'sso'

export interface RemoteFailure { reason: UnavailableReason, server: RemoteServer }

interface FetchError { statusCode?: number, data?: Record<string, unknown> | null }

/**
 * A remote vault call the local binary could not relay (RS3): its `502 { reason, server }`.
 * Anything else is not a remote's state, a local `401` included: a remote's own `401` never
 * reaches the app as one, so a 502 `signed-out` is never the local lock.
 */
export function remoteFailure(error: unknown): RemoteFailure | null {
  const e = error as FetchError | null
  if (e?.statusCode !== 502 || !e.data) return null
  const { reason, server } = e.data as { reason?: unknown, server?: RemoteServer }
  if (typeof reason !== 'string' || !server?.id) return null
  // `timeout` reads as offline: a write that timed out may have landed there after all, so its
  // retry can be a 409 against our own text (the editor keeps it; docs: remote-servers.md).
  const kind: UnavailableReason = reason === 'signed-out' || reason === 'incompatible'
    ? reason
    : reason === 'redirect' ? 'sso' : 'offline'
  return { reason: kind, server: { id: server.id, name: server.name ?? server.id } }
}

/**
 * A write (create, rename, move, delete) a remote server never got (RS6): its message, or null
 * for any other refusal. The binary relays the call as one request: nothing changed anywhere.
 */
export function refusedMessage(error: unknown, t: (key: string, params: Record<string, string>) => string): string | null {
  const f = remoteFailure(error)
  return f && t('remotes.refused', { reason: t(`remotes.unavailable.${f.reason}.title`, { name: f.server.name }) })
}

export type SignInError
  = | { kind: 'wrong', attemptsLeft?: number }
    | { kind: 'wait', seconds: number }
    | { kind: 'email' }
    | { kind: 'taken' }
    | { kind: 'url', reason: 'offline' | 'sso' | 'incompatible' | 'no-lock' | 'not-fluffmind' }
    | { kind: 'other', message?: string }

const URL_REASONS = ['offline', 'sso', 'incompatible', 'no-lock', 'not-fluffmind'] as const

/**
 * A refusal of `POST /api/remotes` or `…/sign-in` (RS2), for the form. Its `401` is the remote
 * refusing the secret (`attemptsLeft`), unless `localSessionEnded` says this app's own session
 * ended meanwhile (the gate answers 401 too).
 */
export function signInError(error: unknown): SignInError {
  const e = error as FetchError | null
  const data = e?.data ?? {}
  const number = (v: unknown) => typeof v === 'number' ? v : undefined
  if (e?.statusCode === 401) {
    const left = number(data.attemptsLeft)
    return left === undefined ? { kind: 'wrong' } : { kind: 'wrong', attemptsLeft: left }
  }
  if (e?.statusCode === 429) return { kind: 'wait', seconds: number(data.retryAfter) ?? 30 }
  if (e?.statusCode === 409) return { kind: 'taken' }
  const reason = data.reason
  if (reason === 'email') return { kind: 'email' }
  const url = URL_REASONS.find(r => r === reason)
  if (url) return { kind: 'url', reason: url }
  return { kind: 'other', message: typeof data.error === 'string' ? data.error : undefined }
}

/**
 * After a `401` on `/api/remotes*`: whether it was this app's session that ended (locked, signed
 * out elsewhere), confirmed by `GET /api/session` answering `401` too. A network error is not.
 */
export async function localSessionEnded(): Promise<boolean> {
  return $fetch('/api/session').then(() => false, (e: FetchError) => e?.statusCode === 401)
}
