import { isAuthEnabled } from '../utils/auth'
import { bootstrapWorkspace } from '../vault/sync'

export default defineNitroPlugin(() => {
  // No vault while `nuxi generate` prerenders the SPA shell.
  if (import.meta.prerender || isAuthEnabled()) return

  bootstrapWorkspace('default').catch((error: unknown) => {
    console.error('[vault] Failed to bootstrap workspace at server start:', error)
  })
})
