import type { MaybeRefOrGetter } from 'vue'
import { computed, reactive, ref, toValue, watch } from 'vue'
import type { NoteSummary } from '../utils/vault-types'

import { remoteFailure, type RemoteFailure } from '../utils/remotes'
import { buildVaultTree, slugifyFolderName, type VaultTreeNode } from '../utils/vault-tree'

export interface VaultNotes { notes: NoteSummary[], folders?: string[] }

// One list per vault, shared by the sidebar, tabs, panes and tag view. Kept across mounts (no
// empty flash when a vault comes back) and fetched again on each mount. Not useFetch: a key
// whose components all unmounted came back empty (Nuxt 4 purge), e.g. on a vault round trip.
const store = reactive<Record<string, VaultNotes>>({})
/** The vault's last list request failed. */
const failed = reactive<Record<string, boolean>>({})
/** Why a remote vault's last list request failed (offline, signed out…: RS5). */
const unreachable = reactive<Record<string, RemoteFailure | null>>({})
const loading = new Map<string, Promise<void>>()

function load(vault: string, force = false): Promise<void> {
  const running = loading.get(vault)
  if (running && !force) return running
  const next = $fetch<VaultNotes>(vaultApi(vault, 'notes'))
    .then((data) => {
      store[vault] = data
      failed[vault] = false
      unreachable[vault] = null
    }, (error) => {
      // The last list stays; `error` tells a failed first load from an empty vault.
      failed[vault] = true
      unreachable[vault] = remoteFailure(error)
    })
    .finally(() => {
      if (loading.get(vault) === next) loading.delete(vault)
    })
  loading.set(vault, next)
  return next
}

/** The notes of one vault; `ready` settles once the first answer is in. */
export function useVaultNotes(vault: MaybeRefOrGetter<string>) {
  const data = computed<VaultNotes | undefined>(() => store[toValue(vault)])
  const ready = load(toValue(vault))
  // A vault getter (NoteDialogs) can change without a remount: fetch the new vault then.
  watch(() => toValue(vault), v => void load(v))
  return {
    data,
    ready,
    pending: computed(() => !data.value),
    /** No list could be loaded (an empty vault has `data` with no notes). */
    error: computed(() => !data.value && !!failed[toValue(vault)]),
    /** With `error`: a remote vault the local binary could not reach (its 502 reason). */
    unavailable: computed(() => failed[toValue(vault)] ? unreachable[toValue(vault)] ?? null : null),
    refresh: () => load(toValue(vault), true),
  }
}

/** The loaded notes of a vault, outside a component (none before its first answer). */
export function notesOf(vault: string) {
  return store[vault]?.notes ?? []
}

/** After a write: a new request, never one that started before the write. */
export async function refreshVaultNotes(vault: string) {
  await load(vault, true)
}

function storageKey(vault: string): string {
  return `fluffmind-sidebar-expanded:${vault}`
}

function readExpanded(vault: string): Set<string> {
  if (!import.meta.client) return new Set()
  try {
    const parsed = JSON.parse(localStorage.getItem(storageKey(vault)) ?? '[]') as unknown
    return new Set(Array.isArray(parsed) ? parsed.filter((p): p is string => typeof p === 'string') : [])
  }
  catch {
    return new Set()
  }
}

function writeExpanded(vault: string, paths: Set<string>) {
  try {
    localStorage.setItem(storageKey(vault), JSON.stringify([...paths]))
  }
  catch {
    // Private mode or full storage: the tree still works, it just forgets.
  }
}

/** The sidebar's file tree of one vault; folders open per vault, kept in localStorage. */
export function useVaultTree(vault: MaybeRefOrGetter<string>) {
  const { data, pending, refresh } = useVaultNotes(vault)

  // Another tab, an agent or a peer wrote to the vault: refresh the tree (PRD-042 T5), or the
  // attachment list for an attachment (ADR-026: not in the tree); `index` may be either.
  useVaultInvalidate(vault, (event) => {
    if (event.reason !== 'note-write') refreshAttachments(toValue(vault))
    if (event.reason !== 'attachment') void refresh()
  })

  const expanded = ref<Set<string>>(readExpanded(toValue(vault)))
  watch(() => toValue(vault), (v) => {
    expanded.value = readExpanded(v)
  })

  const tree = computed<VaultTreeNode[]>(() => buildVaultTree(data.value?.notes ?? [], data.value?.folders ?? []))

  function isExpanded(path: string): boolean {
    return expanded.value.has(path)
  }

  function setExpanded(path: string, open: boolean) {
    if (expanded.value.has(path) === open) return
    const next = new Set(expanded.value)
    if (open) next.add(path)
    else next.delete(path)
    expanded.value = next
    writeExpanded(toValue(vault), next)
  }

  /** Opens every folder above a note, so the current note shows in the tree. */
  function expandTo(noteId: string) {
    const parts = noteId.split('/')
    for (let i = 1; i < parts.length; i++) setExpanded(parts.slice(0, i).join('/'), true)
  }

  async function createFolder(parent: string | null, name: string) {
    const slug = slugifyFolderName(name)
    if (!slug) return
    const path = parent ? `${parent}/${slug}` : slug
    await $fetch(vaultApi(toValue(vault), 'folders'), { method: 'POST', body: { path } })
    if (parent) setExpanded(parent, true)
    setExpanded(path, true)
    await refresh()
  }

  return { notes: computed(() => data.value?.notes ?? []), tree, pending, refresh, isExpanded, setExpanded, expandTo, createFolder }
}
