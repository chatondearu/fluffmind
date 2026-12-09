import { shallowRef } from 'vue'

import type { PaletteMode } from '../utils/palette'

// The one command palette (PRD-044 UI-4): `⌘K`, `⌘O`, "Switch vault…", "Open a note to the
// right…" and the editor's `[[` picker all open it, in a mode.

export interface PaletteRequest {
  mode: PaletteMode
  /** A picked note goes here instead of opening (the link picker, "Open a note to the right…"). */
  onPick?: (id: string) => void
  /** The link picker of a line (`[[`): also lists vault files, a picked one's path goes here. */
  onPickFile?: (path: string) => void
  /** Closed without a pick (Esc, the scrim, another request). */
  onCancel?: () => void
}

const request = shallowRef<PaletteRequest | null>(null)

export function usePalette() {
  function open(mode: PaletteMode, opts: Omit<PaletteRequest, 'mode'> = {}) {
    request.value?.onCancel?.()
    request.value = { mode, ...opts }
  }

  /** `picked`: the request's own action ran, so it is not cancelled. */
  function close(picked = false) {
    const current = request.value
    request.value = null
    if (!picked) current?.onCancel?.()
  }

  return { request, open, close }
}
