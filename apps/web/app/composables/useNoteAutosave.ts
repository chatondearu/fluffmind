import { watchDebounced } from '@vueuse/core'
import { $fetch } from 'ofetch'
import { blockPlainText, serializeDocument } from '@fluffmind/editor-blocks'
import type { BlockNode } from '@fluffmind/editor-blocks'
import type { Ref } from 'vue'

import { parseNoteSourceFile } from '../utils/note-source'
import { isBodyEmpty, blocksWithTitle } from '../utils/note-title'
import { isDocumentEmpty, noteIdFromBlocks } from '../utils/note-document'
import {
  autosaveSnapshot,
  frontmatterEqual,
  shouldAutosave,
} from '../utils/note-autosave'
import { i18n } from './useLocale'
import { noteApi, vaultApi } from './useVaultRoute'
import { refreshVaultNotes } from './useVaultTree'

export type AutosaveStatus = 'idle' | 'saving' | 'saved' | 'error'
export type EditorMode = 'blocks' | 'source'

const AUTOSAVE_DEBOUNCE_MS = 1500
const AUTOSAVE_MAX_WAIT_MS = 8000

function extractErrorMessage(err: unknown): string {
  const asRecord = err as {
    data?: { message?: string, statusMessage?: string, error?: string }
    statusMessage?: string
    message?: string
  }
  return asRecord?.data?.error
    ?? asRecord?.data?.statusMessage
    ?? asRecord?.data?.message
    ?? asRecord?.statusMessage
    ?? asRecord?.message
    ?? i18n.global.t('note.saveFailed')
}

function resolvePayload(options: {
  noteId: Ref<string>
  title: Ref<string>
  blocks: Ref<BlockNode[]>
  isNew: Ref<boolean>
  frontmatter?: Ref<Record<string, unknown>>
  editorMode?: Ref<EditorMode>
  sourceText?: Ref<string>
}): { content: string, frontmatter?: Record<string, unknown> } | { error: string } | null {
  if (options.editorMode?.value === 'source' && options.sourceText) {
    const parsed = parseNoteSourceFile(options.sourceText.value)
    if (parsed.error) {
      return { error: parsed.error }
    }
    const content = parsed.content
    if (!content.trim() && !options.title.value.trim()) {
      return null
    }
    return {
      content,
      frontmatter: parsed.frontmatter,
    }
  }

  const documentBlocks = blocksWithTitle(options.title.value, options.blocks.value)
  if (isDocumentEmpty(documentBlocks) || (isBodyEmpty(options.blocks.value) && !options.title.value.trim())) {
    return null
  }

  const content = serializeDocument({ blocks: documentBlocks })
  if (!content.trim() && !options.title.value.trim()) {
    return null
  }

  return {
    content,
    frontmatter: options.frontmatter?.value,
  }
}

export function useNoteAutosave(options: {
  /** The vault the note lives in: fixed for the editor's life, so a late save never moves. */
  vault: string
  noteId: Ref<string>
  title: Ref<string>
  blocks: Ref<BlockNode[]>
  isNew: Ref<boolean>
  frontmatter?: Ref<Record<string, unknown>>
  editorMode?: Ref<EditorMode>
  sourceText?: Ref<string>
  folderPrefix?: Ref<string | null>
  onCreated: (id: string) => void | Promise<void>
}) {
  const status = ref<AutosaveStatus>('idle')
  const errorMessage = ref<string | null>(null)
  /** The editor holds changes the file does not have yet. */
  const dirty = ref(false)
  const lastSavedSnapshot = ref<string | null>(null)
  /** sha256 of last successfully written file; sent as expectedContentHash on PUT. */
  const lastSavedContentHash = ref<string | null>(null)
  let saveInFlight = false
  let saveQueued = false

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

    const saveBody: {
      content: string
      frontmatter?: Record<string, unknown>
      expectedContentHash?: string
    } = {
      content: payload.content,
    }
    if (options.frontmatter) {
      saveBody.frontmatter = options.editorMode?.value === 'source' && payload.frontmatter
        ? payload.frontmatter
        : options.frontmatter.value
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
        let created: { contentHash: string }
        try {
          created = await $fetch<{ contentHash: string }>(vaultApi(options.vault, 'notes'), { method: 'POST', body: { id, ...saveBody } })
        } catch (error) {
          const asRecord = error as { statusCode?: number }
          if (asRecord.statusCode === 409) {
            id = `${id}-${Date.now().toString(36).slice(-4)}`
            created = await $fetch<{ contentHash: string }>(vaultApi(options.vault, 'notes'), { method: 'POST', body: { id, ...saveBody } })
          } else {
            throw error
          }
        }
        options.isNew.value = false
        options.noteId.value = id
        lastSavedSnapshot.value = snapshot
        lastSavedContentHash.value = created.contentHash
        await refreshVaultNotes(options.vault)
        await options.onCreated(id)
      } else {
        if (lastSavedContentHash.value) {
          saveBody.expectedContentHash = lastSavedContentHash.value
        }
        const updated = await $fetch<{ contentHash: string }>(
          noteApi(options.vault, options.noteId.value),
          { method: 'PUT', body: saveBody },
        )
        lastSavedSnapshot.value = snapshot
        lastSavedContentHash.value = updated.contentHash
        await refreshVaultNotes(options.vault)
      }

      status.value = 'saved'
      dirty.value = !isClean()
    } catch (error) {
      status.value = 'error'
      errorMessage.value = extractErrorMessage(error)
    } finally {
      saveInFlight = false
      if (saveQueued) {
        saveQueued = false
        void persist()
      }
    }
  }

  const sources = () => [
    options.blocks.value,
    options.title.value,
    options.frontmatter?.value,
    options.sourceText?.value,
    // editorMode intentionally omitted: a mode switch alone must not save.
  ] as const

  watchDebounced(sources, () => { void persist() }, { debounce: AUTOSAVE_DEBOUNCE_MS, maxWait: AUTOSAVE_MAX_WAIT_MS, deep: true })

  // "Saving…" from the first keystroke (UI-5 save state), not only once the debounce ends;
  // an edit that changes nothing on disk (a mode switch, undo) stays "Saved".
  watch(sources, () => {
    dirty.value = !isClean()
  }, { deep: true })

  onBeforeUnmount(() => {
    void persist()
  })

  return {
    status,
    errorMessage,
    dirty,
    saveNow: persist,
    markClean: () => {
      markClean()
      dirty.value = false
    },
    isClean,
  }
}

export function displayTitleFromBlocks(blocks: BlockNode[]): string {
  const heading = blocks.find(block => block.type === 'heading')
  if (heading) {
    const title = blockPlainText(heading).trim()
    if (title) return title
  }
  const paragraph = blocks.find(block => block.type === 'paragraph')
  if (paragraph) {
    const line = blockPlainText(paragraph).split('\n')[0]?.trim() ?? ''
    if (line && !line.startsWith('/')) return line
  }
  return i18n.global.t('note.untitled')
}
