import { watchDebounced } from '@vueuse/core'
import { $fetch } from 'ofetch'
import type { BlockNode } from '@fluffmind/editor-blocks'
import type { Ref } from 'vue'
import { getCurrentInstance, onBeforeUnmount, ref, watch } from 'vue'

import { blocksWithTitle, type TitleHeading } from '../utils/note-title'
import { noteIdFromBlocks } from '../utils/note-document'
import {
  autosaveSnapshot,
  type EditorMode,
  frontmatterEqual,
  resolvePayload,
  saveFields,
  shouldAutosave,
} from '../utils/note-autosave'
import type { WrittenFrontmatter } from '../utils/note-source'
import { remoteFailure, type RemoteFailure } from '../utils/remotes'
import { lastSave, onWindowClose } from '../utils/window-close'
import { i18n } from './useLocale'
import { onNoteOpen } from './useOpenNotes'
import { useRemoteRetry } from './useRemoteRetry'
import { noteApi, vaultApi } from './useVaultRoute'
import { refreshVaultNotes } from './useVaultTree'

export type AutosaveStatus = 'idle' | 'saving' | 'saved' | 'error'

/** `frontmatterText`: the frontmatter written, from a binary that reads Markdown mode's. */
type SaveAnswer = { contentHash: string, frontmatterText?: string }

const AUTOSAVE_DEBOUNCE_MS = 1500
const AUTOSAVE_MAX_WAIT_MS = 8000

function extractErrorMessage(err: unknown): string {
  const asRecord = err as {
    statusCode?: number
    data?: { message?: string, statusMessage?: string, error?: string }
    statusMessage?: string
    message?: string
  }
  // The file changed on disk since it was read or last saved: never overwritten. Moved or
  // deleted meanwhile (`gone`, ADR-028 § 7): never recreated at its old path.
  if (asRecord?.statusCode === 409) return i18n.global.t((asRecord.data as { reason?: string } | undefined)?.reason === 'gone' ? 'note.gone' : 'note.conflict')
  // Markdown mode's frontmatter the binary would not read (PRD-049 D17): nothing written.
  if ((asRecord?.data as { reason?: string } | undefined)?.reason === 'bad-frontmatter')
    return i18n.global.t('note.frontmatterRefused', { detail: asRecord.data?.error ?? '' })
  return asRecord?.data?.error
    ?? asRecord?.data?.statusMessage
    ?? asRecord?.data?.message
    ?? asRecord?.statusMessage
    ?? asRecord?.message
    ?? i18n.global.t('note.saveFailed')
}

export function useNoteAutosave(options: {
  /** The vault the note lives in: fixed for the editor's life, so a late save never moves. */
  vault: string
  noteId: Ref<string>
  title: Ref<string>
  /** The first-line heading `title` was read from (`resolvePayload`). */
  heading?: Ref<TitleHeading | null>
  blocks: Ref<BlockNode[]>
  isNew: Ref<boolean>
  frontmatter?: Ref<Record<string, unknown>>
  editorMode?: Ref<EditorMode>
  sourceText?: Ref<string>
  /**
   * The frontmatter as last read or written, set again by each save: given only when the read
   * had one (`frontmatterText`), Markdown mode then saves its frontmatter as typed.
   */
  writtenFrontmatter?: Ref<WrittenFrontmatter | null>
  folderPrefix?: Ref<string | null>
  /** sha256 of the file as read (`GET /api/notes/:id`): the first save names it too. */
  contentHash?: string | null
  onCreated: (id: string) => void | Promise<void>
}) {
  const status = ref<AutosaveStatus>('idle')
  const errorMessage = ref<string | null>(null)
  /** The last save was refused because the remote server could not be reached (RS6). */
  const remote = ref<RemoteFailure | null>(null)
  /** The editor holds changes the file does not have yet. */
  const dirty = ref(false)
  const lastSavedSnapshot = ref<string | null>(null)
  /** sha256 of the file as read, then as last written; sent as expectedContentHash on PUT. */
  const lastSavedContentHash = ref<string | null>(options.contentHash ?? null)
  let saveInFlight = false
  let saveQueued = false
  /** `flush` callers waiting for the saves in flight (and the one queued behind) to end. */
  let idle: Array<() => void> = []

  function currentSnapshot(): string | null {
    const payload = resolvePayload(options)
    if (!payload || 'error' in payload) return null
    return autosaveSnapshot(payload)
  }

  /** Mark the current editor state as clean (no pending save). */
  function markClean() {
    lastSavedSnapshot.value = currentSnapshot()
  }

  function isClean(): boolean {
    const snapshot = currentSnapshot()
    if (snapshot === null) return true
    return !shouldAutosave(snapshot, lastSavedSnapshot.value)
  }

  async function persist() {
    const payload = resolvePayload(options)
    if (!payload) {
      return
    }
    if ('error' in payload) {
      status.value = 'error'
      errorMessage.value = payload.error
      return
    }

    const snapshot = autosaveSnapshot(payload)
    if (!shouldAutosave(snapshot, lastSavedSnapshot.value)) {
      return
    }

    // Sync frontmatter panel from source only when values actually differ.
    // Replacing the object on every persist re-triggers the deep watcher and loops.
    if (
      options.editorMode?.value === 'source'
      && options.frontmatter
      && payload.frontmatter
      && !frontmatterEqual(options.frontmatter.value, payload.frontmatter)
    ) {
      options.frontmatter.value = payload.frontmatter
    }

    const saveBody = saveFields(payload, { ...options, typed: !!options.writtenFrontmatter })
    // The properties this save writes, for Markdown mode's next view of the frontmatter.
    const data = JSON.parse(JSON.stringify(saveBody.frontmatter ?? payload.frontmatter ?? {})) as Record<string, unknown>
    const written = (answer: { frontmatterText?: string }) => {
      if (options.writtenFrontmatter)
        options.writtenFrontmatter.value = typeof answer.frontmatterText === 'string' ? { text: answer.frontmatterText, data } : null
    }

    if (saveInFlight) {
      saveQueued = true
      return
    }

    saveInFlight = true
    status.value = 'saving'
    errorMessage.value = null

    try {
      if (options.isNew.value) {
        const folder = options.folderPrefix?.value ?? null
        const documentBlocks = blocksWithTitle(options.title.value, options.blocks.value)
        let id = noteIdFromBlocks(documentBlocks, folder)
        let created: SaveAnswer
        try {
          created = await $fetch<SaveAnswer>(vaultApi(options.vault, 'notes'), { method: 'POST', body: { id, ...saveBody } })
        } catch (error) {
          const asRecord = error as { statusCode?: number }
          if (asRecord.statusCode === 409) {
            id = `${id}-${Date.now().toString(36).slice(-4)}`
            created = await $fetch<SaveAnswer>(vaultApi(options.vault, 'notes'), { method: 'POST', body: { id, ...saveBody } })
          } else {
            throw error
          }
        }
        options.isNew.value = false
        options.noteId.value = id
        lastSavedSnapshot.value = snapshot
        lastSavedContentHash.value = created.contentHash
        written(created)
        await refreshVaultNotes(options.vault)
        await options.onCreated(id)
      } else {
        if (lastSavedContentHash.value) {
          saveBody.expectedContentHash = lastSavedContentHash.value
        }
        const updated = await $fetch<SaveAnswer>(
          noteApi(options.vault, options.noteId.value),
          { method: 'PUT', body: saveBody },
        )
        lastSavedSnapshot.value = snapshot
        lastSavedContentHash.value = updated.contentHash
        written(updated)
        await refreshVaultNotes(options.vault)
      }

      status.value = 'saved'
      remote.value = null
      dirty.value = !isClean()
    } catch (error) {
      status.value = 'error'
      remote.value = remoteFailure(error)
      errorMessage.value = extractErrorMessage(error)
    } finally {
      saveInFlight = false
      if (saveQueued) {
        saveQueued = false
        void persist()
      }
      // A queued save that had nothing to write does not set it again.
      if (!saveInFlight) {
        idle.forEach(resolve => resolve())
        idle = []
      }
    }
  }

  /** Saves now and waits for every save in flight: the desktop window's close. */
  async function flush() {
    await persist()
    while (saveInFlight)
      await new Promise<void>(resolve => idle.push(resolve))
  }
  // A failed save (a 409 included) keeps its edits: the window's close asks first.
  onWindowClose({ flush, unsaved: () => status.value === 'error' || !isClean() })
  // A move of this note saves it first; a change made elsewhere reloads it while clean.
  onNoteOpen({
    vault: options.vault,
    id: () => options.noteId.value,
    flush,
    unsaved: () => saveInFlight || status.value === 'error' || !isClean(),
    hash: () => lastSavedContentHash.value,
  })
  useRemoteRetry(options.vault, remote, () => void persist())

  const sources = () => [
    options.blocks.value,
    options.title.value,
    options.heading?.value,
    options.frontmatter?.value,
    options.sourceText?.value,
    // editorMode intentionally omitted: a mode switch alone must not save.
  ] as const

  watchDebounced(sources, () => { void persist() }, { debounce: AUTOSAVE_DEBOUNCE_MS, maxWait: AUTOSAVE_MAX_WAIT_MS, deep: true })

  // "Saving…" from the first keystroke (UI-5 save state), not only once the debounce ends;
  // an edit that changes nothing on disk (a mode switch, undo) stays "Saved".
  watch(sources, () => {
    dirty.value = !isClean()
    // Back to what was last saved (an undo after a refused save): nothing to save or retry.
    // Not when nothing can be saved (`null`: a YAML error keeps its message).
    if (status.value === 'error' && lastSavedSnapshot.value !== null && currentSnapshot() === lastSavedSnapshot.value) {
      status.value = 'saved'
      errorMessage.value = null
      remote.value = null
    }
  }, { deep: true })

  if (getCurrentInstance()) {
    onBeforeUnmount(() => {
      lastSave(flush())
    })
  }

  return {
    status,
    errorMessage,
    remote,
    dirty,
    saveNow: persist,
    flush,
    markClean: () => {
      markClean()
      dirty.value = false
    },
    isClean,
  }
}
