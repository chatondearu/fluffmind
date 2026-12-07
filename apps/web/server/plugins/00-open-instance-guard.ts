import { isAuthEnabled } from '../utils/auth'
import { openInstanceMessage, openInstanceReason } from '../utils/open-instance'

// Fail fast instead of serving an unauthenticated vault to the network (S0, refactor direction 2026-12).
export default defineNitroPlugin(() => {
  // `nuxi generate` prerenders the SPA shell (PLAN-043 R4a): no server listens there.
  if (import.meta.prerender || isAuthEnabled())
    return
  const reason = openInstanceReason(process.env, import.meta.dev)
  if (!reason)
    return
  console.error(openInstanceMessage(reason))
  process.exit(1)
})
