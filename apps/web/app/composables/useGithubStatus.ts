import type { SnapshotStatus } from './useVaults'

/** The branch's writer marker at the last fetch (ADR-034 § 5): `instance` empty = unreadable. */
export interface BranchWriter { instance: string, label: string, since: string, ours: boolean }

/** `GET /api/vaults/{vault}/git` (github.rs, vault owners): `remote` is null for a plain vault. */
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

/** A GitHub vault's status, `null` for a plain vault or a caller who does not own it. */
export function fetchGithubStatus(vault: string): Promise<GithubStatus | null> {
  return $fetch<GithubStatus>(`/api/vaults/${encodeURIComponent(vault)}/git`)
    .then(s => (s.remote ? s : null), () => null)
}

/** Commits waiting for "Apply" (`update = "notify"`): the banner shows them. */
export function pendingUpdate(status: GithubStatus | null): number {
  const remote = status?.snapshot?.remote
  return remote?.update === 'notify' ? remote.behind : 0
}
