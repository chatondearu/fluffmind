import { useMediaQuery } from '@vueuse/core'
import { useI18n } from 'vue-i18n'

import { PHONE_HIDDEN_SECTIONS } from '../utils/platform'
import { pickVault } from '../utils/settings'
import { NARROW_QUERY } from '../utils/tree-menu'
import { lastVault } from './useShell'
import { loadVaults } from './useVaults'

/** Below 768px (shell.css): the app's mobile layout. */
export function useMobile() {
  return useMediaQuery(NARROW_QUERY)
}

export type SettingsSection = 'appearance' | 'vault' | 'agents' | 'security' | 'modules' | 'servers' | 'team' | 'account' | 'about'

/**
 * Settings (PRD-044 UI-9): the sections this session has, and the vault the Vault section
 * shows (the current one, else the last visited, else the first; Agents is app-wide). Modules for
 * admins and the solo owner, even with no module (Modules1, 2026-12-14: its empty state says so).
 * Team is for admins, and for owners of a vault (its Vault access tab), in team mode only.
 * Servers where remote servers can be added (RS5, `/api/session` `remotes`). About (privacy
 * policy, licences) in the Android app only: its build alone holds the licence list.
 */
export async function useSettings() {
  // Composables first: none may run after the await (vue-i18n and useState need the setup).
  const { t } = useI18n()
  const { vaults, vaultId, team, admin, session, android } = useVaults()
  const remembered = useState('vault-id', () => 'default')
  await loadVaults()
  // The remembered vault itself, not `vaultId`: that one already falls back to the first
  // vault, which would hide the last visited one after a reload.
  const id = pickVault(vaults.value.map(v => v.id), [remembered.value, lastVault()])
  if (id && id !== vaultId.value) remembered.value = id
  const vault = computed(() => vaults.value.find(v => v.id === vaultId.value) ?? null)
  const owns = computed(() => vaults.value.some(v => v.role === 'owner'))
  const sections = computed(() => {
    const list: { id: SettingsSection, label: string, icon: string }[] = [
      { id: 'appearance', label: t('settings.appearance.title'), icon: 'i-lucide-sun' },
      { id: 'vault', label: t('settings.vault.section'), icon: 'i-lucide-folder' },
      { id: 'agents', label: t('settings.agents.title'), icon: 'i-lucide-key-round' },
      { id: 'security', label: t('settings.security.title'), icon: 'i-lucide-lock' },
    ]
    if (!team.value || admin.value)
      list.push({ id: 'modules', label: t('settings.modules.title'), icon: 'i-lucide-puzzle' })
    if (session.value?.remotes)
      list.push({ id: 'servers', label: t('settings.servers.title'), icon: 'i-lucide-server' })
    if (team.value && (admin.value || owns.value))
      list.push({ id: 'team', label: t('settings.team.title'), icon: 'i-lucide-users' })
    // Last: every session has it, and the prototype (screenshots) does not.
    list.push({ id: 'account', label: t('settings.account.title'), icon: 'i-lucide-user' })
    if (android.value)
      list.push({ id: 'about', label: t('settings.about.title'), icon: 'i-lucide-info' })
    return android.value ? list.filter(s => !PHONE_HIDDEN_SECTIONS.includes(s.id)) : list
  })
  return { vault, vaults, sections, team, admin, session, android }
}
