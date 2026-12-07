import { requireWorkspacePermission } from '../utils/auth'
import { subscribeVaultInvalidate } from '../vault/vault-invalidate'

/**
 * Vault invalidate events of the active workspace as Server-Sent Events, one JSON
 * `vault-invalidate` per message (PRD-042 T5). Replaces `/ws/vault`; the Rust front door
 * serves the same stream (PLAN-043 R4a).
 */
export default defineEventHandler(async (event) => {
  const workspaceId = await requireWorkspacePermission(event, 'note', 'read')
  const stream = createEventStream(event)
  const unsubscribe = subscribeVaultInvalidate(workspaceId, (change) => {
    void stream.push(JSON.stringify(change))
  })
  stream.onClosed(async () => {
    unsubscribe()
    await stream.close()
  })
  return stream.send()
})
