import { isAuthEnabled } from '../utils/auth'
import { openInstanceMessage, openInstanceReason } from '../utils/open-instance'

// Fail fast instead of serving an unauthenticated vault to the network (S0, refactor direction 2026-12).
export default defineNitroPlugin(() => {
  if (isAuthEnabled())
    return
  const reason = openInstanceReason(process.env, import.meta.dev)
  if (!reason)
    return
  console.error(openInstanceMessage(reason))
  process.exit(1)
})
