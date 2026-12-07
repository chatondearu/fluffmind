import { requireWorkspacePermission } from '../../utils/auth'
import { rethrowVaultMutationError } from '../../utils/vault-mutation-error'
import { coreRequest, isCoreEnabled, type CoreSnapshotStatus } from '../../vault/core'

/** "Snapshot now" for a core-backed vault (PLAN-043 R3); answers with the resulting status. */
export default defineEventHandler(async (event) => {
  const workspaceId = await requireWorkspacePermission(event, 'note', 'write')
  if (!isCoreEnabled()) {
    throw createError({ statusCode: 404, statusMessage: 'Snapshots need FLUFFMIND_CORE_URL' })
  }
  const snapshot = await coreRequest<CoreSnapshotStatus>('POST', workspaceId, 'snapshot', {})
    .catch(rethrowVaultMutationError)
  return { snapshot }
})
