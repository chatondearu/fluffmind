import { ref } from 'vue'

export type ToastTone = 'info' | 'error'

export interface ToastItem {
  id: number
  message: string
  tone: ToastTone
}

/** DESIGN.md § toast: auto-dismiss after 5 s, except errors (closed by hand). */
export const TOAST_DURATION_MS = 5000

const toasts = ref<ToastItem[]>([])
let nextId = 0

function dismiss(id: number) {
  toasts.value = toasts.value.filter(t => t.id !== id)
}

function show(message: string, tone: ToastTone = 'info') {
  const id = ++nextId
  toasts.value = [...toasts.value, { id, message, tone }]
  if (tone !== 'error')
    setTimeout(dismiss, TOAST_DURATION_MS, id)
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
  return { toasts, show, dismiss, copy }
}
