import { useEventListener } from '@vueuse/core'
import { getCurrentInstance, ref, watch } from 'vue'
import { onBeforeRouteLeave, onBeforeRouteUpdate } from 'vue-router'

/**
 * Asks before leaving a page whose edits are not on disk: a route change opens the page's
 * confirm dialog (bound to `leaving`, answered with `settle`), closing or reloading the tab
 * asks the browser. `flush` first saves what can be saved; only what is still unsaved asks.
 * `routes`: the page is the route's (the left pane); the right pane is not left by a route change.
 */
export function useLeaveGuard(options: {
  unsaved: () => boolean
  flush?: () => Promise<unknown>
  routes: boolean
}) {
  const leaving = ref(false)
  let answer: ((leave: boolean) => void) | null = null

  async function confirmLeave(): Promise<boolean> {
    if (options.unsaved()) await options.flush?.()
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

  if (getCurrentInstance()) {
    if (options.routes) {
      onBeforeRouteLeave(confirmLeave)
      onBeforeRouteUpdate(confirmLeave)
    }
    useEventListener(window, 'beforeunload', (event: BeforeUnloadEvent) => {
      if (options.unsaved()) event.preventDefault()
    })
  }

  return { leaving, settle, confirmLeave }
}
