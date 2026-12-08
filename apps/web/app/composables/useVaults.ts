import { reactive } from 'vue'
import { useI18n } from 'vue-i18n'

export type VaultRole = 'read' | 'write' | 'owner'
export interface VaultInfo { id: string, name: string, role: VaultRole }
export interface SessionInfo {
  mode: 'none' | 'pin' | 'password' | 'users'
  user?: { id: number, email: string, name: string, admin: boolean }
}

// Shared like the vault notes (useVaultTree.ts): kept across mounts, fetched again on each.
const store = reactive<{ vaults?: VaultInfo[], session?: SessionInfo, failed: boolean }>({ failed: false })
let loading: Promise<void> | null = null

/** `GET /api/vaults` and `GET /api/session`, once at a time; resolves when both answered. */
export function loadVaults(): Promise<void> {
  loading ??= Promise.all([
    $fetch<VaultInfo[]>('/api/vaults').then((v) => {
      store.vaults = v
      store.failed = false
    }, () => {
      store.failed = true
    }),
    $fetch<SessionInfo>('/api/session').then((s) => {
      store.session = s
    }, () => {}),
  ]).then(() => {}).finally(() => {
    loading = null
  })
  return loading
}

/** The session's vaults (`GET /api/vaults`, R5a) and the one of the current URL. */
export function useVaults() {
  const { t } = useI18n()
  const vaultId = useVaultId()
  void loadVaults()

  const vaults = computed<VaultInfo[]>(() => store.vaults
    ?? (store.failed ? [{ id: vaultId.value, name: t('shell.myVault'), role: 'owner' }] : []))
  // Not (yet) in the list: read-only once the list is known, writable while it loads.
  const current = computed<VaultInfo>(() => vaults.value.find(v => v.id === vaultId.value)
    ?? { id: vaultId.value, name: vaultId.value, role: store.vaults ? 'read' : 'write' })
  const readOnly = computed(() => current.value.role === 'read')
  const session = computed(() => store.session)
  const team = computed(() => store.session?.mode === 'users')
  const lockable = computed(() => store.session?.mode === 'pin' || store.session?.mode === 'password')
  /** PRD-044 § Vault switcher: "Add vault…" for the solo owner and team admins. */
  const canAddVault = computed(() => !team.value || !!store.session?.user?.admin)

  return { vaultId, vaults, current, readOnly, session, team, lockable, canAddVault }
}

/** The vault ids of the session, once loaded (`/` picks one). */
export async function vaultIds(): Promise<string[]> {
  await loadVaults()
  return (store.vaults ?? []).map(v => v.id)
}
