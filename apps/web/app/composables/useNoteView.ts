import type { MaybeRefOrGetter } from 'vue'
import { computed, reactive, ref, toValue } from 'vue'

// The note page's view state (PRD-044 UI-5): Rendered / Markdown per vault, the note width,
// and the save state the top bar shows for the left pane's note. Kept in localStorage, like
// the tabs (useShell.ts): per browser, no server state. Module state (the app is an SPA),
// so key handlers can read and set it outside a component.

export type ViewMode = 'rendered' | 'markdown'
export type NoteWidth = 'readable' | 'full'
export interface SaveState { vault: string, id: string, status: 'saved' | 'saving' | 'error' | 'offline' }

function read(key: string): string | null {
  try {
    return localStorage.getItem(key)
  }
  catch {
    return null
  }
}

function write(key: string, value: string) {
  try {
    localStorage.setItem(key, value)
  }
  catch {
    // Private mode or full storage: the choice holds until the page reloads.
  }
}

const viewKey = (vault: string) => `fluffmind-view:${vault}`
const WIDTH_KEY = 'fluffmind-note-width'

const modes = reactive<Record<string, ViewMode>>({})
const width = ref<NoteWidth | null>(null)
const save = ref<SaveState | null>(null)

/** Rendered or Markdown, remembered per vault (`⌘⇧M`, the top bar's "Editor mode"). */
export function useViewMode(vault: MaybeRefOrGetter<string>) {
  return computed<ViewMode>({
    get: () => {
      const v = toValue(vault)
      return modes[v] ?? (read(viewKey(v)) === 'markdown' ? 'markdown' : 'rendered')
    },
    set: (mode) => {
      const v = toValue(vault)
      modes[v] = mode
      write(viewKey(v), mode)
    },
  })
}

/** Settings → Appearance → Note width: the note column at 720px or the full width. */
export function useNoteWidth() {
  return computed<NoteWidth>({
    get: () => width.value ?? (read(WIDTH_KEY) === 'full' ? 'full' : 'readable'),
    set: (next) => {
      width.value = next
      write(WIDTH_KEY, next)
    },
  })
}

/** The left pane's note publishes its save state; the top bar shows it. */
export function useSaveState() {
  return save
}

export interface OutlineItem { blockId: string, level: number, text: string }
const outline = ref<{ vault: string, id: string, items: OutlineItem[] } | null>(null)

/** The left pane's headings, live (the rail's Outline tab). */
export function useNoteOutline() {
  return outline
}
