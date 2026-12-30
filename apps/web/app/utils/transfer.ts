// Export and import of a vault (card android-3): the answers of
// `/api/vaults/{vault}/export` and `…/import`, and what Settings → Vault says of them.

export interface ImportReport {
  added: string[]
  identical: string[]
  renamed: { path: string, savedAs: string }[]
  refused: { path: string, reason: string }[]
}

export const exportUrl = (vault: string) => `/api/vaults/${encodeURIComponent(vault)}/export`
export const importUrl = (vault: string) => `/api/vaults/${encodeURIComponent(vault)}/import`

/** Why an entry was left out: the binary's `reason`s, each with its sentence. */
const ENTRY_REASONS = [
  'unsafe-path',
  'symlink',
  'special',
  'hidden',
  'outside-roots',
  'too-large',
  'not-a-folder',
  'symlinked-folder',
  'bad-name',
  'unreadable',
  'name-taken',
  'write-failed',
]

/** The i18n key of one refused entry; one this build does not know reads as not written. */
export function entryReason(reason: string): string {
  return `settings.vault.transfer.reason.${ENTRY_REASONS.includes(reason) ? reason : 'write-failed'}`
}

const REFUSALS = ['too-large', 'too-many', 'file-too-large', 'tree-limit']

interface FetchFailure {
  statusCode?: number
  data?: { reason?: string, error?: string }
}

/**
 * Why a whole export or import was refused: the i18n key, and the binary's own message (it
 * names the file) for the toast when the key takes it.
 */
export function transferRefusal(error: unknown, direction: 'export' | 'import'): { key: string, detail: string } {
  const { statusCode, data } = (error ?? {}) as FetchFailure
  const detail = data?.error ?? ''
  const key = (name: string) => ({ key: `settings.vault.transfer.${name}`, detail })
  if (data?.reason && REFUSALS.includes(data.reason)) return key(`${direction}Refused.${data.reason}`)
  if (direction === 'import' && statusCode === 400) return key('importRefused.not-a-zip')
  return key(`${direction}Failed`)
}
