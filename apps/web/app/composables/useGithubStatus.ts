import type { SnapshotStatus } from './useVaults'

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
  }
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
