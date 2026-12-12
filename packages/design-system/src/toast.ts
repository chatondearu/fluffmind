import { ref } from 'vue'

export type ToastTone = 'info' | 'error'

/** One button in an info toast ("Undo"): running it closes the toast. */
export interface ToastAction {
  label: string
  run: () => void
}

export interface ToastItem {
  id: number
  message: string
  tone: ToastTone
  action?: ToastAction
}

/** DESIGN.md § toast: auto-dismiss after 5 s, except errors (closed by hand). */
export const TOAST_DURATION_MS = 5000
/** A toast with an action stays longer, its time paused while hovered or focused. */
export const ACTION_TOAST_DURATION_MS = 10000

const toasts = ref<ToastItem[]>([])
let nextId = 0

/** Auto-dismiss timers: `left` ms remain, counted from `since` while `handle` runs. */
const timers = new Map<number, { handle?: ReturnType<typeof setTimeout>, left: number, since: number }>()

function arm(id: number, ms: number) {
  timers.set(id, { handle: setTimeout(dismiss, ms, id), left: ms, since: Date.now() })
}

function dismiss(id: number) {
  clearTimeout(timers.get(id)?.handle)
  timers.delete(id)
  toasts.value = toasts.value.filter(t => t.id !== id)
}

/** Stops a toast's countdown (pointer over it, focus in it); `resume` restarts what was left. */
function pause(id: number) {
  const timer = timers.get(id)
  if (!timer?.handle) return
  clearTimeout(timer.handle)
  timer.handle = undefined
  timer.left -= Date.now() - timer.since
}

function resume(id: number) {
  const timer = timers.get(id)
  if (timer && !timer.handle) arm(id, Math.max(timer.left, 0))
}

/** A toast's action button: it runs once, and the toast goes. */
function act(id: number) {
  const action = toasts.value.find(t => t.id === id)?.action
  dismiss(id)
  action?.run()
}

function show(message: string, tone: ToastTone = 'info', action?: ToastAction) {
  const id = ++nextId
  toasts.value = [...toasts.value, { id, message, tone, ...(action ? { action } : {}) }]
  if (tone !== 'error')
    arm(id, action ? ACTION_TOAST_DURATION_MS : TOAST_DURATION_MS)
  return id
}

/** Copies text and says so: `copied` on success, `failed` (an error toast) otherwise. */
async function copy(text: string, copied: string, failed: string) {
  try {
    await navigator.clipboard.writeText(text)
    show(copied)
    return true
  }
  catch {
    // No clipboard (plain-HTTP LAN bind, denied permission): never claim it worked.
    show(failed, 'error')
    return false
  }
}

/** One app-wide toast queue, shown by the `FluffmindToaster` mounted once in the app. */
export function useToast() {
  return { toasts, show, dismiss, act, pause, resume, copy }
}
