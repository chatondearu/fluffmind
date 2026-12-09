import type { MaybeRefOrGetter } from 'vue'
import { computed, reactive, shallowRef, toValue } from 'vue'

import type { AttachmentEntry } from '../utils/attachments'

// One attachment list per vault (`GET /api/attachments`, ADR-026 § 3), like the note list:
// image lines resolve against it. Fetched again after an own upload or delete and on a vault
// event `attachment` (`useVaultTree`'s stream).
const store = reactive<Record<string, AttachmentEntry[]>>({})
const loading = new Map<string, Promise<void>>()

function load(vault: string, force = false): Promise<void> {
  const running = loading.get(vault)
  if (running && !force) return running
  const next = $fetch<{ attachments: AttachmentEntry[] }>(vaultApi(vault, 'attachments'))
    .then((data) => {
      store[vault] = data.attachments
    }, () => {
      // The last list stays; with none, image lines show as not found rather than loading.
      store[vault] ??= []
    })
    .finally(() => {
      if (loading.get(vault) === next) loading.delete(vault)
    })
  loading.set(vault, next)
  return next
}

/** The vault's attachments; undefined until the first answer. */
export function useAttachments(vault: MaybeRefOrGetter<string>) {
  void load(toValue(vault))
  return {
    attachments: computed(() => store[toValue(vault)]),
    refresh: () => load(toValue(vault), true),
  }
}

/** The vault's list as last fetched (by a note page), without fetching: the `[[` picker's. */
export function cachedAttachments(vault: string): AttachmentEntry[] | undefined {
  return store[vault]
}

/** A vault event said its attachments changed: a list already shown is fetched again. */
export function refreshAttachments(vault: string) {
  if (store[vault]) void load(vault, true)
}

const attachTarget = shallowRef<(() => void) | null>(null)

/**
 * "Attach file" (the top bar, the mobile `⋯` menu): opens the file picker of the left pane's
 * editor; null when no editable note is shown there (Markdown mode, a board, a `read` role).
 * Called from the click itself, so the browser lets the picker open.
 */
export function useAttachTarget() {
  return attachTarget
}
