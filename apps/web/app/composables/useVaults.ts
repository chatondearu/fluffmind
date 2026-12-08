import { useI18n } from 'vue-i18n'

export type VaultRole = 'read' | 'write' | 'owner'
export interface VaultInfo { id: string, name: string, role: VaultRole }
export interface SessionInfo {
  mode: 'none' | 'pin' | 'password' | 'users'
  user?: { id: number, email: string, name: string, admin: boolean }
}

/**
 * The session's vaults (`GET /api/vaults`, R5a) and the one of the current URL. The Node
 * server has no vault list: it serves one vault, shown as "My vault".
 */
export function useVaults() {
  const { t } = useI18n()
  const vaultId = useVaultId()
  const { data, error } = useFetch<VaultInfo[]>('/api/vaults', { key: 'vaults' })
  const { data: session } = useFetch<SessionInfo>('/api/session', { key: 'session' })

  const vaults = computed<VaultInfo[]>(() => data.value
    ?? (error.value ? [{ id: vaultId.value, name: t('shell.myVault'), role: 'owner' }] : []))
  // Not (yet) in the list: read-only once the list is known, writable while it loads.
  const current = computed<VaultInfo>(() => vaults.value.find(v => v.id === vaultId.value)
    ?? { id: vaultId.value, name: vaultId.value, role: data.value ? 'read' : 'write' })
  const readOnly = computed(() => current.value.role === 'read')
  const team = computed(() => session.value?.mode === 'users')
  const lockable = computed(() => session.value?.mode === 'pin' || session.value?.mode === 'password')
  /** PRD-044 § Vault switcher: "Add vault…" for the solo owner and team admins. */
  const canAddVault = computed(() => !team.value || !!session.value?.user?.admin)

  return { vaultId, vaults, current, readOnly, session, team, lockable, canAddVault }
}
