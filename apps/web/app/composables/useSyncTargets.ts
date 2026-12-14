import type { ModuleInfo } from '../utils/modules'
import type { SyncTarget } from '../utils/sync'
import { targetKinds } from '../utils/sync'

/** `/api/vaults/{vault}/sync/targets`, the base of one target's routes when `id` is given. */
export function syncApi(vault: string, id?: string, action?: string) {
  const base = `/api/vaults/${encodeURIComponent(vault)}/sync/targets`
  return [base, id && encodeURIComponent(id), action].filter(Boolean).join('/')
}

/** Test connection on unsaved settings (card sync-4): nothing is saved. */
export function syncProbeApi(vault: string) {
  return `/api/vaults/${encodeURIComponent(vault)}/sync/probe`
}

/** The vault's `age` key (card sync-5): its recipient, never the secret after its creation. */
export function syncKeyApi(vault: string) {
  return `/api/vaults/${encodeURIComponent(vault)}/sync/key`
}

/**
 * A vault's sync targets (card sync-4), shared by the sidebar's status and Settings → Vault →
 * Synchronisation: `null` until loaded, `[]` when none is visible (no sync module on for the
 * vault, or a reader: 403). Callers load again on an SSE `sync` event.
 */
export function useSyncTargets(vault: string) {
  const targets = useState<SyncTarget[] | null>(`sync-targets:${vault}`, () => null)
  /** `modules`: the caller's `/api/modules` answer, else fetched here. */
  async function load(known?: ModuleInfo[]) {
    // No sync module on for the vault: its targets route is a 404, so it is never asked.
    const modules = known ?? await $fetch<ModuleInfo[]>('/api/modules').catch(() => [])
    targets.value = targetKinds(modules, vault).length
      ? await $fetch<{ targets: SyncTarget[] }>(syncApi(vault)).then(r => r.targets, () => [])
      : []
  }
  return { targets, load }
}
