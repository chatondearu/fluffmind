import type { MaybeRefOrGetter } from 'vue'
import { computed, reactive, toValue, watch } from 'vue'
import type { NoteSummary } from '../utils/vault-types'

import { refreshAttachments, useAttachments } from './useAttachments'
import { refreshPages, usePages } from './usePages'
import { useSpecialFolders } from './useSpecialFolders'
import type { VaultInvalidateClientEvent } from './useVaultInvalidate'
import { vaultInfo } from './useVaults'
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

/** After a write: a new request, never one that started before the write. False: it failed. */
export async function refreshVaultNotes(vault: string): Promise<boolean> {
  await load(vault, true)
  return !failed[vault]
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

/** The open folders of each vault, shared so a move (`moveExpanded`) reaches the sidebar. */
const expandedStore = reactive<Record<string, Set<string>>>({})

function expandedOf(vault: string): Set<string> {
  return expandedStore[vault] ?? readExpanded(vault)
}

function storeExpanded(vault: string, next: Set<string>) {
  expandedStore[vault] = next
  writeExpanded(vault, next)
}

/** Opens or closes one folder of a vault's tree. */
export function setFolderExpanded(vault: string, path: string, open: boolean) {
  const current = expandedOf(vault)
  if (current.has(path) === open) return
  const next = new Set(current)
  if (open) next.add(path)
  else next.delete(path)
  storeExpanded(vault, next)
}

/** A folder moved (`to`) or was deleted (`null`): it and the folders in it stay open or closed. */
export function moveExpanded(vault: string, from: string, to: string | null) {
  const current = expandedOf(vault)
  const inside = (p: string) => p === from || p.startsWith(`${from}/`)
  if (![...current].some(inside)) return
  storeExpanded(vault, new Set([...current].flatMap(p => !inside(p) ? [p] : to === null ? [] : [to + p.slice(from.length)])))
}

/**
 * The sidebar's file tree of one vault; folders open per vault, kept in localStorage. `onEvent`
 * gets each of the vault's events too (the shell follows moves, ADR-028 § 7).
 */
export function useVaultTree(vault: MaybeRefOrGetter<string>, onEvent?: (event: VaultInvalidateClientEvent) => void) {
  const { data, pending, refresh } = useVaultNotes(vault)

  // Another tab, an agent or a peer wrote to the vault: refresh the tree (PRD-042 T5), or the
  // attachment list for an attachment (ADR-026: not in the tree); `index` may be either.
  useVaultInvalidate(vault, (event) => {
    // A Git snapshot run changes no file the tree shows.
    if (event.reason === 'snapshot') return
    if (event.reason !== 'note-write') {
      refreshAttachments(toValue(vault))
      refreshPages(toValue(vault))
    }
    // A page save (`page`) changes no note either.
    if (event.reason !== 'attachment' && event.reason !== 'page') void refresh()
    onEvent?.(event)
  })

  watch(() => toValue(vault), (v) => {
    expandedStore[v] ??= readExpanded(v)
  }, { immediate: true })

  // Attachment files are rows too (MR2); "Show special folders" is this browser's choice.
  const { attachments } = useAttachments(vault)
  const { pages } = usePages(vault)
  const showSpecial = useSpecialFolders(vault)
  const tree = computed<VaultTreeNode[]>(() => buildVaultTree(
    data.value?.notes ?? [],
    data.value?.folders ?? [],
    attachments.value ?? [],
    { show: showSpecial.value, templates: vaultInfo(toValue(vault))?.templates },
    pages.value ?? [],
  ))

  function isExpanded(path: string): boolean {
    return expandedStore[toValue(vault)]?.has(path) ?? false
  }

  function setExpanded(path: string, open: boolean) {
    setFolderExpanded(toValue(vault), path, open)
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
