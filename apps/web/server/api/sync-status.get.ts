import { isAuthEnabled } from '../utils/auth'
import { rethrowVaultMutationError } from '../utils/vault-mutation-error'
import { coreRequest, isCoreEnabled, type CoreSnapshotStatus } from '../vault/core'
import { getWorkspaceSyncStatus } from '../vault/sync'
import { resolveActiveWorkspaceId } from '../vault/workspace'

export default defineEventHandler(async (event) => {
  const workspaceId = isAuthEnabled()
    ? await resolveActiveWorkspaceId(event)
    : 'default'

  // Core-backed vaults have no git-live working copy: report the Rust snapshot (PLAN-043 R3).
  if (isCoreEnabled()) {
    const snapshot = await coreRequest<CoreSnapshotStatus>('GET', workspaceId, 'snapshot')
      .catch(rethrowVaultMutationError)
    return { snapshot }
  }

  const status = await getWorkspaceSyncStatus(workspaceId)
  if (!status) {
    throw createError({ statusCode: 503, statusMessage: 'VAULT_PATH is not configured' })
  }
  return status
})
