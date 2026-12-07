import { watchDebounced } from '@vueuse/core'
import { $fetch } from 'ofetch'
import { blockPlainText, serializeDocument } from '@fluffmind/editor-blocks'
import type { BlockNode } from '@fluffmind/editor-blocks'
import type { Ref } from 'vue'

import { buildNoteSourceFile, parseNoteSourceFile } from '../utils/note-source'
import { isBodyEmpty, blocksWithTitle } from '../utils/note-title'
import { isDocumentEmpty, noteIdFromBlocks } from '../utils/note-document'
import {
  autosaveSnapshot,
  frontmatterEqual,
  shouldAutosave,
} from '../utils/note-autosave'
import { useDaemonNotes } from './useDaemonNotes'
import { i18n } from './useLocale'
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
  const lastSavedSnapshot = ref<string | null>(null)
  /** sha256 of last successfully written file; sent as expectedContentHash on PUT. */
  const lastSavedContentHash = ref<string | null>(null)
  const { enabled: daemonEnabled, putNote: putDaemonNote } = useDaemonNotes()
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
      // Portable: AUTH_DISABLED + daemonUrl → daemon PUT (via /__daemon), not Git vault API.
      if (daemonEnabled.value) {
        const folder = options.folderPrefix?.value ?? null
        const documentBlocks = blocksWithTitle(options.title.value, options.blocks.value)
        const id = options.isNew.value
          ? noteIdFromBlocks(documentBlocks, folder)
          : options.noteId.value
        const fileContent = buildNoteSourceFile(saveBody.frontmatter ?? {}, saveBody.content)
        const written = await putDaemonNote(id, fileContent)
        if (options.isNew.value) {
          options.isNew.value = false
          options.noteId.value = written.id
          lastSavedSnapshot.value = snapshot
          lastSavedContentHash.value = written.contentHash
          await refreshVaultNotes()
          await options.onCreated(written.id)
        }
        else {
          // Mesh prefix may rewrite short ids; keep the editor on the written path.
          if (written.id !== options.noteId.value)
            options.noteId.value = written.id
          lastSavedSnapshot.value = snapshot
          lastSavedContentHash.value = written.contentHash
          await refreshVaultNotes()
        }
      }
      else if (options.isNew.value) {
        const folder = options.folderPrefix?.value ?? null
        const documentBlocks = blocksWithTitle(options.title.value, options.blocks.value)
        let id = noteIdFromBlocks(documentBlocks, folder)
        let created: { contentHash: string }
        try {
          created = await $fetch<{ contentHash: string }>('/api/notes', { method: 'POST', body: { id, ...saveBody } })
        } catch (error) {
          const asRecord = error as { statusCode?: number }
          if (asRecord.statusCode === 409) {
            id = `${id}-${Date.now().toString(36).slice(-4)}`
            created = await $fetch<{ contentHash: string }>('/api/notes', { method: 'POST', body: { id, ...saveBody } })
          } else {
            throw error
          }
        }
        options.isNew.value = false
        options.noteId.value = id
        lastSavedSnapshot.value = snapshot
        lastSavedContentHash.value = created.contentHash
        await refreshVaultNotes()
        await options.onCreated(id)
      } else {
        if (lastSavedContentHash.value) {
          saveBody.expectedContentHash = lastSavedContentHash.value
        }
        const updated = await $fetch<{ contentHash: string }>(
          `/api/notes/${options.noteId.value}`,
          { method: 'PUT', body: saveBody },
        )
        lastSavedSnapshot.value = snapshot
        lastSavedContentHash.value = updated.contentHash
        await refreshVaultNotes()
      }

      status.value = 'saved'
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

  watchDebounced(
    () => [
      options.blocks.value,
      options.title.value,
      options.frontmatter?.value,
      options.sourceText?.value,
      // editorMode intentionally omitted: a mode switch alone must not save.
    ] as const,
    () => { void persist() },
    { debounce: AUTOSAVE_DEBOUNCE_MS, maxWait: AUTOSAVE_MAX_WAIT_MS, deep: true },
  )

  onBeforeUnmount(() => {
    void persist()
  })

  return {
    status,
    errorMessage,
    saveNow: persist,
    markClean,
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
