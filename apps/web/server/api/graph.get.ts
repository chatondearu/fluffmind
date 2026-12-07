import { getVaultGraph } from '../mcp/handlers'
import { isAuthEnabled, requireWorkspacePermission } from '../utils/auth'
import { rethrowVaultMutationError } from '../utils/vault-mutation-error'
import { resolveActiveWorkspaceId } from '../vault/workspace'

export default defineEventHandler(async (event) => {
  const workspaceId = isAuthEnabled()
    ? await resolveActiveWorkspaceId(event)
    : 'default'

  if (isAuthEnabled()) {
    await requireWorkspacePermission(event, 'note', 'read')
  }

  // Read from the Rust core when FLUFFMIND_CORE_URL is set (PLAN-043 R2b).
  return getVaultGraph(workspaceId).catch(rethrowVaultMutationError)
})
