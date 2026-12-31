import { watchDebounced } from '@vueuse/core'
import type { Ref } from 'vue'
import { computed, getCurrentInstance, onBeforeUnmount, ref, watch } from 'vue'

import { remoteFailure, type RemoteFailure } from '../utils/remotes'
import { lastSave, onWindowClose } from '../utils/window-close'
import { i18n } from './useLocale'
import { onNoteOpen } from './useOpenNotes'
import { useRemoteRetry } from './useRemoteRetry'
import { noteApi } from './useVaultRoute'
import { refreshVaultNotes } from './useVaultTree'

// Autosave of a board (PRD-044 UI-7), as notes save (useNoteAutosave): debounced, one write at
// a time, each write naming the hash of the file as read, then as last written
// (`expectedContentHash`), so a change made elsewhere meanwhile is a 409, never overwritten.

/**
 * `frontmatterText`: Markdown mode's frontmatter as typed, fences included (PRD-049 D17): sent
 * instead of `frontmatter`, which still holds the properties it reads as.
 */
export interface BoardFile { content: string, frontmatter: Record<string, unknown>, frontmatterText?: string }

const DEBOUNCE_MS = 1500
const MAX_WAIT_MS = 8000

export function useBoardAutosave(options: {
  /** Fixed for the board's life, so a late save never lands in another vault or note. */
  vault: string
  id: string
  /** What the file should hold; `null` while it cannot be saved (a YAML error). */
  file: Ref<BoardFile | null>
  /** sha256 of the file as read (`GET /api/notes/:id`): the first save names it too. */
  contentHash?: string | null
  /** After each write: the file written and the frontmatter text the binary answered. */
  onSaved?: (file: BoardFile, frontmatterText: string | undefined) => void
}) {
  const status = ref<'saved' | 'saving' | 'error'>('saved')
  const errorMessage = ref<string | null>(null)
  /** The last write was refused because the remote server could not be reached (RS6). */
  const remote = ref<RemoteFailure | null>(null)
  const snapshot = (f: BoardFile | null) => f && JSON.stringify(f)
  const saved = ref(snapshot(options.file.value))
  let hash: string | null = options.contentHash ?? null
  let inFlight = false
  let queued = false
  /** `flush` callers waiting for the writes in flight (and the one queued behind) to end. */
  let idle: Array<() => void> = []

  const dirty = computed(() => {
    const now = snapshot(options.file.value)
    return now !== null && now !== saved.value
  })

  // Back to what was last written (an undo after a refused write): nothing to write or retry.
  watch(dirty, (now) => {
    if (now || status.value !== 'error' || !options.file.value) return
    status.value = 'saved'
    errorMessage.value = null
    remote.value = null
  })

  async function persist() {
    const file = options.file.value
    const now = snapshot(file)
    if (!file || now === saved.value) return
    if (inFlight) {
      queued = true
      return
    }
    inFlight = true
    status.value = 'saving'
    try {
      // The binary takes one of the two (`frontmatterText` wins: Markdown mode, PRD-049 D17).
      const fields = file.frontmatterText === undefined
        ? { content: file.content, frontmatter: file.frontmatter }
        : { content: file.content, frontmatterText: file.frontmatterText }
      const body = hash ? { ...fields, expectedContentHash: hash } : fields
      const res = await $fetch<{ contentHash: string, frontmatterText?: string }>(noteApi(options.vault, options.id), { method: 'PUT', body })
      hash = res.contentHash
      options.onSaved?.(file, res.frontmatterText)
      saved.value = now
      status.value = 'saved'
      errorMessage.value = null
      remote.value = null
      // Tags and the file's frontmatter show in the sidebar.
      await refreshVaultNotes(options.vault)
    }
    catch (err) {
      const e = err as { statusCode?: number, data?: { error?: string, message?: string, reason?: string } }
      status.value = 'error'
      remote.value = remoteFailure(err)
      errorMessage.value = e.statusCode === 409
        ? i18n.global.t(e.data?.reason === 'gone' ? 'note.gone' : 'board.conflict')
        : e.data?.reason === 'bad-frontmatter'
          // Markdown mode's frontmatter the binary would not read: nothing written, text kept.
          ? i18n.global.t('board.frontmatterRefused', { detail: e.data.error ?? '' })
          : e.data?.error ?? e.data?.message ?? i18n.global.t('board.saveFailed')
    }
    finally {
      inFlight = false
      if (queued) {
        queued = false
        void persist()
      }
      if (!inFlight) {
        idle.forEach(resolve => resolve())
        idle = []
      }
    }
  }

  /** Writes now and waits for every write in flight: the desktop window's close. */
  async function flush() {
    await persist()
    while (inFlight)
      await new Promise<void>(resolve => idle.push(resolve))
  }

  watchDebounced(options.file, () => void persist(), { debounce: DEBOUNCE_MS, maxWait: MAX_WAIT_MS, deep: true })
  if (getCurrentInstance()) onBeforeUnmount(() => lastSave(flush()))
  // A failed write (a 409 included) keeps its edits: the window's close asks first.
  onWindowClose({ flush, unsaved: () => status.value === 'error' || dirty.value })
  onNoteOpen({ vault: options.vault, id: () => options.id, flush, unsaved: () => inFlight || status.value === 'error' || dirty.value, hash: () => hash })
  useRemoteRetry(options.vault, remote, () => void persist())

  return {
    status,
    errorMessage,
    remote,
    dirty,
    saveNow: persist,
    flush,
    /** The current state is what the file holds (after a lossless mode switch). */
    markClean: () => {
      saved.value = snapshot(options.file.value) ?? saved.value
    },
  }
}
