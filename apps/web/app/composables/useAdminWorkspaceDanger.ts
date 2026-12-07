/**
 * Shared danger-zone mutations for instance-admin workspace ops.
 * Destructive confirms use FluffmindConfirmDialog with type-to-confirm (mounted by the caller).
 */

import { useI18n } from 'vue-i18n'

export interface AdminWorkspaceDangerTarget {
  organizationId: string
  slug: string
  name?: string
  gitRemoteUrl?: string | null
  githubLinked?: boolean
}

export interface UseAdminWorkspaceDangerOptions {
  /** Called after a successful mutation (reload lists, etc.). */
  onAfterMutation?: () => void | Promise<void>
  /** Called after a successful workspace delete (e.g. navigate away). */
  onDeleted?: (workspace: AdminWorkspaceDangerTarget) => void | Promise<void>
}

export interface AdminConfirmActionState {
  open: boolean
  title: string
  description: string
  confirmValue: string
  confirmLabel: string
  inputLabel: string
}

export interface AdminPromptDialogState {
  open: boolean
  title: string
  description: string
  placeholder: string
  confirmLabel: string
  initialValue: string
}

function extractErrorMessage(error: unknown, fallback: string): string {
  const asRecordError = error as { data?: { message?: string }, message?: string }
  return asRecordError.data?.message || asRecordError.message || fallback
}

export function useAdminWorkspaceDanger(options: UseAdminWorkspaceDangerOptions = {}) {
  const { t } = useI18n()
  const actionError = ref<string | null>(null)

  const confirmAction = reactive<AdminConfirmActionState>({
    open: false,
    title: '',
    description: '',
    confirmValue: '',
    confirmLabel: t('admin.confirmAction.confirm'),
    inputLabel: '',
  })

  const promptDialog = reactive<AdminPromptDialogState>({
    open: false,
    title: '',
    description: '',
    placeholder: '',
    confirmLabel: t('admin.confirmAction.submit'),
    initialValue: '',
  })

  let confirmResolve: ((value: string | null) => void) | null = null
  let promptResolve: ((value: string | null) => void) | null = null

  watch(() => confirmAction.open, (isOpen) => {
    if (!isOpen && confirmResolve) {
      const resolve = confirmResolve
      confirmResolve = null
      resolve(null)
    }
  })

  watch(() => promptDialog.open, (isOpen) => {
    if (!isOpen && promptResolve) {
      const resolve = promptResolve
      promptResolve = null
      resolve(null)
    }
  })

  function onConfirmAction(): void {
    if (!confirmResolve)
      return
    const resolve = confirmResolve
    confirmResolve = null
    const value = confirmAction.confirmValue
    confirmAction.open = false
    resolve(value)
  }

  function onPromptConfirm(value: string): void {
    if (!promptResolve)
      return
    const resolve = promptResolve
    promptResolve = null
    promptDialog.open = false
    resolve(value.trim() || null)
  }

  /**
   * Ask the operator to echo `slug` (or folder name). Returns trimmed value or null.
   */
  function requestSlugConfirmation(expected: string, label: string): Promise<string | null> {
    return new Promise((resolve) => {
      confirmResolve = resolve
      confirmAction.title = t('admin.danger.confirmTitle')
      confirmAction.description = t('admin.confirmAction.description', { question: label, value: expected })
      confirmAction.confirmValue = expected
      confirmAction.confirmLabel = t('admin.confirmAction.confirm')
      confirmAction.inputLabel = t('admin.confirmAction.inputLabel', { value: expected })
      confirmAction.open = true
    })
  }

  /**
   * Collect org id + folder-name echo for orphan rebind.
   */
  async function requestOrphanRebindConfirm(folderName: string): Promise<{
    organizationId: string
    confirmSlug: string
  } | null> {
    const organizationId = await new Promise<string | null>((resolve) => {
      promptResolve = resolve
      promptDialog.title = t('admin.danger.rebindTitle')
      promptDialog.description = t('admin.danger.rebindDescription', { folder: folderName })
      promptDialog.placeholder = t('admin.danger.rebindPlaceholder')
      promptDialog.confirmLabel = t('admin.confirmAction.continue')
      promptDialog.initialValue = ''
      promptDialog.open = true
    })
    if (!organizationId)
      return null

    const confirmSlug = await requestSlugConfirmation(
      folderName,
      t('admin.danger.rebindQuestion'),
    )
    if (!confirmSlug)
      return null

    return {
      organizationId,
      confirmSlug,
    }
  }

  async function runMutation(
    path: string,
    fetchOptions: { method: 'POST' | 'DELETE', body?: Record<string, unknown> },
  ): Promise<boolean> {
    actionError.value = null
    try {
      await $fetch(path, fetchOptions)
      await options.onAfterMutation?.()
      return true
    }
    catch (error) {
      actionError.value = extractErrorMessage(error, t('admin.danger.actionFailed'))
      return false
    }
  }

  async function resetHard(workspace: AdminWorkspaceDangerTarget): Promise<void> {
    const confirmSlug = await requestSlugConfirmation(
      workspace.slug,
      t('admin.danger.resetHardQuestion'),
    )
    if (!confirmSlug)
      return
    await runMutation(
      `/api/admin/workspaces/${workspace.organizationId}/reset-hard`,
      { method: 'POST', body: { confirmSlug } },
    )
  }

  async function invalidateIndex(workspace: AdminWorkspaceDangerTarget): Promise<void> {
    await runMutation(
      `/api/admin/workspaces/${workspace.organizationId}/invalidate-index`,
      { method: 'POST' },
    )
  }

  async function unlinkGithub(workspace: AdminWorkspaceDangerTarget): Promise<void> {
    await runMutation(
      `/api/admin/workspaces/${workspace.organizationId}/unlink-github`,
      { method: 'POST' },
    )
  }

  async function deleteWorkspace(workspace: AdminWorkspaceDangerTarget): Promise<void> {
    const confirmSlug = await requestSlugConfirmation(
      workspace.slug,
      t('admin.danger.deleteQuestion'),
    )
    if (!confirmSlug)
      return

    actionError.value = null
    try {
      await $fetch(`/api/admin/workspaces/${workspace.organizationId}`, {
        method: 'DELETE',
        body: { confirmSlug },
      })
      // Prefer onDeleted (e.g. navigate away) over a list reload that would 404 the row.
      if (options.onDeleted)
        await options.onDeleted(workspace)
      else
        await options.onAfterMutation?.()
    }
    catch (error) {
      actionError.value = extractErrorMessage(error, t('admin.danger.actionFailed'))
    }
  }

  async function rebindOrphan(folderName: string): Promise<void> {
    const confirm = await requestOrphanRebindConfirm(folderName)
    if (!confirm)
      return

    await runMutation('/api/admin/workspaces/rebind', {
      method: 'POST',
      body: {
        organizationId: confirm.organizationId,
        folderName,
        confirmSlug: confirm.confirmSlug,
      },
    })
  }

  return {
    actionError,
    confirmAction,
    onConfirmAction,
    promptDialog,
    onPromptConfirm,
    resetHard,
    invalidateIndex,
    unlinkGithub,
    deleteWorkspace,
    rebindOrphan,
    requestSlugConfirmation,
    requestOrphanRebindConfirm,
  }
}
