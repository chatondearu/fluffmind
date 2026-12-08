import { closeHook } from '../utils/window-close'

// Read by the desktop window of the binary (ADR-027) only; a browser never calls it.
export default defineNuxtPlugin(() => {
  (window as unknown as { __fluffmindClose: ReturnType<typeof closeHook> }).__fluffmindClose = closeHook()
})
