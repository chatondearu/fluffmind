import type { InjectionKey, Ref } from 'vue'

import { moveTarget } from '../utils/palette'
import { vaultInfo } from './useVaults'

// Drag and drop in the file tree (PRD-047 § 6, card M3): a note, folder or file row drags onto a
// folder row or the root zone (the "Notes" header, the zone under the tree) and moves through
// Move to…'s path (`useShell().moveInto`). Fine pointer and desktop width only: touch and the
// keyboard use the row menu.

/** The root zone's key in `over` (no folder path is `/`). */
export const ROOT_ZONE = '/'
/** Never a text type: a row dropped on an editor writes nothing there. */
const TYPE = 'application/x-fluffmind-tree'
const EXPAND_DELAY = 600
/** Edge autoscroll: the band at the top and bottom of the list, and the step per `dragover`. */
const EDGE = 32
const STEP = 12

function treeDrag(vault: Ref<string>, enabled: Ref<boolean>, expand: (path: string) => void) {
  const { moveInto } = useShell()
  const item = ref<{ path: string, folder: boolean, file: boolean } | null>(null)
  /** The zone under the pointer that takes the item: a folder path or `ROOT_ZONE`. */
  const over = ref<string | null>(null)
  /** The zone under the pointer that cannot take it (`data-drop="none"` on its row). */
  const refused = ref<string | null>(null)
  let timer: ReturnType<typeof setTimeout> | undefined
  let timerFor: string | null = null

  /** The folder a zone moves into: the root zone is the first content root, else '' (Q4). */
  const roots = () => vaultInfo(vault.value)?.roots ?? []
  const folderOf = (zone: string) => zone === ROOT_ZONE ? roots()[0] ?? '' : zone
  const allowed = (zone: string) => !!item.value && moveTarget(folderOf(zone), item.value, roots())

  function stopTimer() {
    clearTimeout(timer)
    timerFor = null
  }

  /** `file`: an attachment row (MR2), moved through its own route. */
  function start(event: DragEvent, path: string, folder: boolean, file = false) {
    if (!enabled.value || !event.dataTransfer) return
    event.dataTransfer.effectAllowed = 'move'
    // Only our type: a link's URL or text dropped on an editor would write into its note.
    event.dataTransfer.clearData()
    event.dataTransfer.setData(TYPE, path)
    item.value = { path, folder, file }
  }

  /** `dragover` on a zone: taken (highlight, `move`) or not (`dropEffect = "none"`). */
  function hover(event: DragEvent, zone: string) {
    // Not a row of this tree (a file from the desktop): left to the browser.
    if (!item.value || !event.dataTransfer) return
    if (!allowed(zone)) {
      event.dataTransfer.dropEffect = 'none'
      if (over.value === zone) over.value = null
      refused.value = zone
      return
    }
    event.preventDefault()
    event.dataTransfer.dropEffect = 'move'
    over.value = zone
    refused.value = null
    if (zone !== ROOT_ZONE && timerFor !== zone) {
      stopTimer()
      timerFor = zone
      timer = setTimeout(() => expand(zone), EXPAND_DELAY)
    }
  }

  function leave(event: DragEvent, zone: string) {
    // Moving onto a child of the zone (the row's icon, its `⋯`) is not leaving it; browsers do
    // not all give `relatedTarget`, so the pointer's place says it.
    const { left, right, top, bottom } = (event.currentTarget as HTMLElement).getBoundingClientRect()
    if (event.clientX >= left && event.clientX < right && event.clientY >= top && event.clientY < bottom) return
    if (over.value === zone) over.value = null
    if (refused.value === zone) refused.value = null
    if (timerFor === zone) stopTimer()
  }

  /** Esc, a drop anywhere, or a drag that never left: the tree goes back to rest. */
  function end() {
    item.value = null
    over.value = null
    refused.value = null
    stopTimer()
  }

  function drop(event: DragEvent, zone: string) {
    const moving = item.value
    const ok = allowed(zone)
    end()
    if (!moving || !ok) return
    event.preventDefault()
    void moveInto(vault.value, moving.path, folderOf(zone), moving.folder, moving.file)
  }

  /** `dragover` on the scrolling list: near its top or bottom edge, it scrolls. */
  function autoscroll(event: DragEvent) {
    if (!item.value) return
    const list = event.currentTarget as HTMLElement
    const { top, bottom } = list.getBoundingClientRect()
    if (event.clientY < top + EDGE) list.scrollTop -= STEP
    else if (event.clientY > bottom - EDGE) list.scrollTop += STEP
  }

  return { enabled, item, over, refused, start, hover, leave, drop, end, autoscroll }
}

type TreeDrag = ReturnType<typeof treeDrag>
const KEY: InjectionKey<TreeDrag> = Symbol('tree-drag')

/** The sidebar's drag state, for its tree rows (`useTreeDrag`). */
export function provideTreeDrag(vault: Ref<string>, enabled: Ref<boolean>, expand: (path: string) => void): TreeDrag {
  const drag = treeDrag(vault, enabled, expand)
  provide(KEY, drag)
  return drag
}

export function useTreeDrag(): TreeDrag {
  return inject(KEY)!
}
