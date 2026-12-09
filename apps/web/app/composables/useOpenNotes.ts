import { getCurrentInstance, onBeforeUnmount, reactive } from 'vue'

import { movesWith } from '../utils/shell'

// The editors open on a note (a note or a board, in either pane), for moves (PRD-047 § 6,
// ADR-028 § 7): a move saves the ones under the item first and stops when one cannot, and a
// change made elsewhere reloads a clean one.

export interface OpenNote {
  vault: string
  id: () => string
  /** Saves pending edits; resolves once nothing is in flight. */
  flush: () => Promise<unknown>
  /** Edits the file does not hold: a pending, running or refused save. */
  unsaved: () => boolean
  /** sha256 of the file as last read or written by this editor. */
  hash: () => string | null
}

const open = new Set<OpenNote>()

/** A flush that hangs (a stuck request) stops being waited for after this: the move stops. */
const FLUSH_TIMEOUT_MS = 5000

/** Registers an editor for the calling component's life. */
export function onNoteOpen(note: OpenNote) {
  open.add(note)
  if (getCurrentInstance()) onBeforeUnmount(() => open.delete(note))
}

/** The editor open on a note, if any (one per note: the split refuses a second). */
export function openNote(vault: string, id: string): OpenNote | undefined {
  return [...open].find(n => n.vault === vault && n.id() === id)
}

/**
 * Before a move or delete of `from` (a note, or every note under a folder): the editors on it
 * save; false when one still holds edits its file does not (the move must not go on).
 */
export async function flushNotes(vault: string, from: string, folder: boolean, timeoutMs = FLUSH_TIMEOUT_MS): Promise<boolean> {
  const editors = [...open].filter(n => n.vault === vault && movesWith(n.id(), from, folder))
  let timer: ReturnType<typeof setTimeout> | undefined
  const timeout = new Promise<void>((resolve) => {
    timer = setTimeout(resolve, timeoutMs)
  })
  await Promise.race([Promise.allSettled(editors.map(n => n.flush())), timeout])
  clearTimeout(timer)
  return !editors.some(n => n.unsaved())
}

/** Per note (`<vault>\n<id>`), bumped by its vault's `note-write` event: its pane may reload. */
export const changedNotes = reactive<Record<string, number>>({})

export const noteKey = (vault: string, id: string) => `${vault}\n${id}`

export function noteChanged(vault: string, id: string) {
  const key = noteKey(vault, id)
  changedNotes[key] = (changedNotes[key] ?? 0) + 1
}
