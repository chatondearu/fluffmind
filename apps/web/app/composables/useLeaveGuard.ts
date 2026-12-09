import { useEventListener } from '@vueuse/core'
import { getCurrentInstance, onBeforeUnmount, ref, watch } from 'vue'
import { onBeforeRouteLeave, onBeforeRouteUpdate } from 'vue-router'

/** The right pane's guard: no route change replaces or closes that pane, the split does. */
let rightPane: (() => Promise<boolean>) | null = null

/** Before the split replaces or closes the right pane (`openSplit`, `closeSplit`): may it go? */
export function leaveRightPane(): Promise<boolean> {
  return rightPane ? rightPane() : Promise.resolve(true)
}

/**
 * Asks before leaving a page whose edits are not on disk: a route change opens the page's
 * confirm dialog (bound to `leaving`, answered with `settle`), closing or reloading the tab
 * asks the browser. `flush` first saves what can be saved; only what is still unsaved asks.
 * `routes`: the page is the route's (the left pane); the right pane is not left by a route change
 * but by the split (`leaveRightPane`).
 * A flush that takes longer than `flushTimeoutMs` (a hung request) stops being waited for: ask.
 */
export function useLeaveGuard(options: {
  unsaved: () => boolean
  flush?: () => Promise<unknown>
  routes: boolean
  flushTimeoutMs?: number
}) {
  const leaving = ref(false)
  let answer: ((leave: boolean) => void) | null = null

  async function confirmLeave(): Promise<boolean> {
    if (options.unsaved() && options.flush) {
      let timer: ReturnType<typeof setTimeout> | undefined
      const timeout = new Promise<void>((resolve) => {
        timer = setTimeout(resolve, options.flushTimeoutMs ?? 5000)
      })
      // A failed flush is a refused save: the page shows it, the check below asks.
      await Promise.race([options.flush().catch(() => {}), timeout])
      clearTimeout(timer)
    }
    if (!options.unsaved()) return true
    leaving.value = true
    return new Promise<boolean>((resolve) => {
      answer = resolve
    })
  }

  function settle(leave: boolean) {
    answer?.(leave)
    answer = null
  }

  watch(leaving, (open) => {
    if (!open) settle(false)
  })

  if (!options.routes) rightPane = confirmLeave
  if (getCurrentInstance()) {
    if (options.routes) {
      onBeforeRouteLeave(confirmLeave)
      onBeforeRouteUpdate(confirmLeave)
    }
    else {
      onBeforeUnmount(() => {
        if (rightPane === confirmLeave) rightPane = null
      })
    }
    useEventListener(window, 'beforeunload', (event: BeforeUnloadEvent) => {
      if (options.unsaved()) event.preventDefault()
    })
  }

  return { leaving, settle, confirmLeave }
}
