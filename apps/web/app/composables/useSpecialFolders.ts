import type { MaybeRefOrGetter } from 'vue'
import { computed, reactive, toValue } from 'vue'

// "Show special folders" (MR2, Settings → Vault): whether the tree shows the `attachments/`
// folders and the templates folder. A view setting kept per vault in this browser's
// localStorage (the `useNoteView` pattern), never shared with the vault's other members.
// Shown by default.

const key = (vault: string) => `fluffmind-special-folders:${vault}`
const store = reactive<Record<string, boolean>>({})

function read(vault: string): boolean {
  try {
    return localStorage.getItem(key(vault)) !== 'hide'
  }
  catch {
    return true
  }
}

export function useSpecialFolders(vault: MaybeRefOrGetter<string>) {
  return computed<boolean>({
    get: () => {
      const v = toValue(vault)
      return store[v] ?? read(v)
    },
    set: (show) => {
      const v = toValue(vault)
      store[v] = show
      try {
        localStorage.setItem(key(v), show ? 'show' : 'hide')
      }
      catch {
        // Private mode or full storage: the choice holds until the page reloads.
      }
    },
  })
}
