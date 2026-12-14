import type { SyncTarget } from '../utils/sync'

/** `/api/vaults/{vault}/sync/targets`, the base of one target's routes when `id` is given. */
export function syncApi(vault: string, id?: string, action?: string) {
  const base = `/api/vaults/${encodeURIComponent(vault)}/sync/targets`
  return [base, id && encodeURIComponent(id), action].filter(Boolean).join('/')
}

/**
 * A vault's sync targets (card sync-4), shared by the sidebar's status and Settings → Vault →
 * Synchronisation: `null` until loaded, `[]` when none is visible (no sync module on: 404; a
 * reader: 403). Callers load again on an SSE `sync` event.
 */
export function useSyncTargets(vault: string) {
  const targets = useState<SyncTarget[] | null>(`sync-targets:${vault}`, () => null)
  async function load() {
    targets.value = await $fetch<{ targets: SyncTarget[] }>(syncApi(vault)).then(r => r.targets, () => [])
  }
  return { targets, load }
}
