import type { MaybeRefOrGetter } from 'vue'
import { computed, reactive, toValue, watch } from 'vue'

import type { AttachmentEntry } from '../utils/attachments'

// One HTML page list per vault (`GET /api/pages`, ADR-033), like the attachment list.
const store = reactive<Record<string, AttachmentEntry[]>>({})
/** The last fetch's refusal per vault, cleared by an answer. */
const errors = reactive<Record<string, unknown>>({})
const loading = new Map<string, Promise<void>>()

function load(vault: string, force = false): Promise<void> {
  const running = loading.get(vault)
  if (running && !force) return running
  const next = $fetch<{ pages: AttachmentEntry[] }>(vaultApi(vault, 'pages'))
    .then((data) => {
      store[vault] = data.pages
      errors[vault] = null
    }, (error: unknown) => {
      // The last list stays. A 403 or 404 (an older remote server) means "no pages".
      store[vault] ??= []
      errors[vault] = error
    })
    .finally(() => {
      if (loading.get(vault) === next) loading.delete(vault)
    })
  loading.set(vault, next)
  return next
}

/** The vault's pages (undefined until the first answer), and the last fetch's refusal. */
export function usePages(vault: MaybeRefOrGetter<string>) {
  void load(toValue(vault))
  watch(() => toValue(vault), v => void load(v))
  return {
    pages: computed(() => store[toValue(vault)]),
    error: computed(() => errors[toValue(vault)] ?? null),
    refresh: () => load(toValue(vault), true),
  }
}

/** A vault event said its files changed: a list already shown is fetched again. */
export function refreshPages(vault: string): Promise<void> {
  return store[vault] ? load(vault, true) : Promise.resolve()
}
