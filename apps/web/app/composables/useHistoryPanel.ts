import { shallowRef } from 'vue'

// The one History panel (card history-4): the note menus and the palette open it on a note.

export interface HistoryRequest {
  vault: string
  id: string
  title: string
  /** Where the focus goes back on close. */
  opener: HTMLElement | null
}

const request = shallowRef<HistoryRequest | null>(null)

export function useHistoryPanel() {
  function open(vault: string, id: string, title: string) {
    // Opened from a menu item (gone by then): that menu's trigger, as `FluffmindDialog` does.
    const active = document.activeElement as HTMLElement | null
    const menu = active?.closest('[role="menu"]')
    const opener = menu?.id ? document.querySelector<HTMLElement>(`[aria-controls="${menu.id}"]`) : active
    request.value = { vault, id, title, opener }
  }
  function close() {
    request.value = null
  }
  return { request, open, close }
}
