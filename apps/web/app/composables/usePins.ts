import { useToast } from '@fluffmind/design-system/src/components'
import type { MaybeRefOrGetter } from 'vue'
import { reactive, toValue } from 'vue'
import { useI18n } from 'vue-i18n'

// Pins per vault, shared by the sidebar and every note menu (same store as the vault notes,
// useVaultTree.ts: kept across mounts, fetched again on each mount).
const store = reactive<Record<string, string[]>>({})
const loading = new Map<string, Promise<void>>()

const url = (vault: string) => `/api/vaults/${encodeURIComponent(vault)}/prefs/pins`

function load(vault: string) {
  let running = loading.get(vault)
  if (!running) {
    running = $fetch<{ pins: string[] }>(url(vault))
      .then((data) => { store[vault] = data.pins })
      // No preferences store (the Node server, a data dir it cannot write): no pins.
      .catch(() => {})
      .finally(() => loading.delete(vault))
    loading.set(vault, running)
  }
  return running
}

/**
 * The signed-in person's pinned notes of a vault (PRD-044 decision 4): per user, per vault,
 * through the R5c preferences API (`/api/vaults/<vault>/prefs/pins`), never in the vault.
 */
export function usePins(vault: MaybeRefOrGetter<string>) {
  const { t } = useI18n()
  void load(toValue(vault))
  const pins = computed(() => store[toValue(vault)] ?? [])

  async function toggle(id: string) {
    const v = toValue(vault)
    const next = pins.value.includes(id) ? pins.value.filter(p => p !== id) : [...pins.value, id]
    try {
      store[v] = (await $fetch<{ pins: string[] }>(url(v), { method: 'PUT', body: { pins: next } })).pins
    }
    catch {
      useToast().show(t('sidebar.actionFailed'), 'error')
    }
  }

  return { pins, toggle }
}
