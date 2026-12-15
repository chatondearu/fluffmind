import type { SnapshotStatus } from './useVaults'

/** The branch's writer marker at the last fetch (ADR-034 § 5): `instance` empty = unreadable. */
export interface BranchWriter { instance: string, label: string, since: string, ours: boolean }

/**
 * `GET /api/vaults/{vault}/git` (github.rs, vault owners): `remote` is null for a vault without
 * GitHub, which has a `snapshot` only in Git `sync` mode (its branch writer, ADR-034 § 5).
 */
export interface GithubStatus {
  remote: string | null
  publicKey?: string | null
  snapshot?: SnapshotStatus & {
    message?: string
    remote?: {
      branch: string
      update: 'auto' | 'notify'
      intervalMinutes: number
      lastFetch: number | null
      behind: number
      pushRefused: boolean
    }
    /** Absent: no marker, every instance pushes. */
    writer?: BranchWriter
  }
}

/** "Claim writer" (`POST …/git/claim`, owners): the status after the claim's push. */
export function claimWriter(vault: string): Promise<GithubStatus> {
  return $fetch<GithubStatus>(`/api/vaults/${encodeURIComponent(vault)}/git/claim`, { method: 'POST', body: {} })
}

/** The writer another instance holds (this one then commits without pushing), else null. */
export function foreignWriter(status: GithubStatus | null): BranchWriter | null {
  const writer = status?.snapshot?.writer
  return writer && !writer.ours ? writer : null
}

/** "Claim writer" applies: snapshots push and this instance is not the branch's writer. */
export function canClaimWriter(status: GithubStatus | null): boolean {
  return status?.snapshot?.mode === 'sync' && !status.snapshot.writer?.ours
}

/** The branch writer in words: none, this instance, or another one with since when. */
export function writerSummary(writer: BranchWriter | null | undefined, t: (key: string, values?: Record<string, string>) => string, locale: string): string {
  if (!writer) return t('settings.vault.github.writerNone')
  if (writer.ours) return t('settings.vault.github.writerOurs')
  const since = writer.since && !Number.isNaN(Date.parse(writer.since)) ? new Date(writer.since).toLocaleString(locale) : '?'
  return t('settings.vault.github.writerOther', { name: writer.label || t('settings.vault.github.anotherInstance'), since })
}

/** A status worth showing: a GitHub vault's, or a Git `sync` vault's (no `remote`, a `snapshot`). */
export function shownGitStatus(status: GithubStatus): GithubStatus | null {
  return status.remote || status.snapshot ? status : null
}

/** A GitHub or Git `sync` vault's status, `null` for a plain vault or a caller who does not own it. */
export function fetchGithubStatus(vault: string): Promise<GithubStatus | null> {
  return $fetch<GithubStatus>(`/api/vaults/${encodeURIComponent(vault)}/git`)
    .then(shownGitStatus, () => null)
}

/** Commits waiting for "Apply" (`update = "notify"`): the banner shows them. */
export function pendingUpdate(status: GithubStatus | null): number {
  const remote = status?.snapshot?.remote
  return remote?.update === 'notify' ? remote.behind : 0
}
