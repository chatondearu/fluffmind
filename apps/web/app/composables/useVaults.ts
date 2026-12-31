import { getCurrentScope, onScopeDispose, reactive } from 'vue'
import { useI18n } from 'vue-i18n'

import type { RemoteServer, RemoteStatus } from '../utils/remotes'

export type VaultRole = 'read' | 'write' | 'owner'
/**
 * A remote server's vault (RS3/RS5) has the id `<server>~<vault>`, its `server` and `status`;
 * `roots`: its content roots, where Move to… goes; the first is its "Vault root" (PRD-047 Q4).
 * `templates`: its templates folder (PRD-049 § 6); absent from an older remote = `templates`.
 */
export interface VaultInfo { id: string, name: string, role: VaultRole, server?: RemoteServer, status?: RemoteStatus, roots?: string[], templates?: string }
export interface SessionInfo {
  mode: 'none' | 'pin' | 'password' | 'users'
  /** A host `git` runs snapshots (UI-8 onboarding). */
  git?: boolean
  /** Solo (UI-9): the server listens on loopback only (a PIN lock needs it). */
  loopback?: boolean
  /** Solo (UI-9): the lock can be set from the UI (not an open instance off loopback). */
  lockEditable?: boolean
  pinLength?: number
  /** Remote servers can be added here (RS5: solo, loopback, not open): Settings → Servers. */
  remotes?: boolean
  /** The AppImage on a desktop: `/api/system/menu-entry` exists. */
  menuEntry?: boolean
  /** Inside the Android app: what cannot work on a phone is hidden (`utils/platform.ts`). */
  android?: boolean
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
  const android = computed(() => !!store.session?.android)
  // The phone's server is always locked, with no secret that opens it again: nothing may lock.
  const lockable = computed(() => !android.value && (store.session?.mode === 'pin' || store.session?.mode === 'password'))
  /** PRD-044 § Vault switcher: "Add vault…" for the solo owner and team admins. */
  const admin = computed(() => !!store.session?.user?.admin)
  const canAddVault = computed(() => !team.value || admin.value)

  return { vaultId, vaults, current, readOnly, session, team, lockable, admin, canAddVault, android }
}

/** Lock (solo PIN/password) or sign out (team): the binary then serves its own page. */
export async function endSession() {
  await $fetch('/logout', { method: 'POST', body: {} }).catch(() => {})
  window.location.reload()
}

export interface SnapshotStatus { mode: string, status: 'off' | 'unavailable' | 'clean' | 'pending' | 'diverged' | 'foreign-writer' | 'error' }

/** At most one status read this often (`refresh`): a burst of vault events asks once. */
const STATUS_GAP_MS = 2000

/** A vault's Git snapshot status (sidebar footer) and its words, updated by "Snapshot now". */
export function useSnapshotStatus(vault: string) {
  const { t } = useI18n()
  const status = useState<SnapshotStatus | undefined>(`snapshot:${vault}`, () => undefined)
  let last = Number.NEGATIVE_INFINITY
  let timer: ReturnType<typeof setTimeout> | undefined
  async function load() {
    last = Date.now()
    status.value = (await $fetch<{ snapshot?: SnapshotStatus }>(vaultApi(vault, 'sync-status')).catch(() => null))?.snapshot
  }
  /** Reads the status now, or once the gap since the last read has passed (never dropped). */
  function refresh() {
    if (timer) return
    const wait = last + STATUS_GAP_MS - Date.now()
    if (wait <= 0) return void load()
    timer = setTimeout(() => {
      timer = undefined
      void load()
    }, wait)
  }
  if (getCurrentScope()) onScopeDispose(() => clearTimeout(timer))
  const label = computed(() => {
    const s = status.value
    if (!s) return ''
    if (s.mode === 'off' || s.status === 'off') return t('sync.snapshot.off')
    return {
      'unavailable': t('sync.snapshot.unavailable'),
      'clean': t('sync.snapshot.clean'),
      'pending': t('sync.snapshot.pending'),
      'diverged': t('sync.snapshot.diverged'),
      'foreign-writer': t('sync.snapshot.foreignWriter'),
      'error': t('sync.snapshot.error'),
    }[s.status]
  })
  return { status, label, refresh }
}

/** A vault of the session as `/api/vaults` gave it, without fetching (none before it answers). */
export function vaultInfo(id: string): VaultInfo | undefined {
  return store.vaults?.find(v => v.id === id)
}

/** The session's first vault, '' until `/api/vaults` answers (or with no vault). */
export function firstVaultId(): string {
  return store.vaults?.[0]?.id ?? ''
}
/** The vault ids of the session, once loaded (`/` picks one). */
export async function vaultIds(): Promise<string[]> {
  await loadVaults()
  return (store.vaults ?? []).map(v => v.id)
}
