<script setup lang="ts">
import { useI18n } from 'vue-i18n'

import type { Grants, Team, TeamUser } from '../../utils/settings'

// Settings → Team (UI-9, prototype teamHtml, team mode): Members, Teams, Vault access and
// Invitations for admins on the R5a API; a vault owner who is not an admin gets Vault access
// on the vaults they own. Below 768px the tabs sit at the bottom of the section, rendered
// after the panel (the focus order follows what you see).
const { t } = useI18n()
const route = useRoute()
const mobile = useMobile()
const { team, admin, vault, vaults, sections } = await useSettings()
if (!sections.value.some(s => s.id === 'team')) await navigateTo('/settings/appearance', { replace: true })

type Tab = 'members' | 'teams' | 'access' | 'invites'
const tabs = computed(() => (admin.value ? ['members', 'teams', 'access', 'invites'] : ['access']) as Tab[])
const tab = ref<Tab>(tabs.value[0] ?? 'access')
const tabLabel = (k: Tab) => ({
  members: t('settings.team.members'),
  teams: t('settings.team.teams'),
  access: t('settings.team.access'),
  invites: t('settings.team.invites'),
})[k]

const users = ref<TeamUser[]>([])
const teams = ref<Team[]>([])
const grants = ref<Record<string, Grants>>({})
const owned = computed(() => vaults.value.filter(v => v.role === 'owner'))

async function load() {
  if (!team.value) return
  const ids = owned.value.map(v => v.id)
  const [u, tm, ...g] = await Promise.all([
    admin.value ? $fetch<TeamUser[]>('/api/admin/users').catch(() => []) : [],
    admin.value ? $fetch<Team[]>('/api/admin/teams').catch(() => []) : [],
    ...ids.map(id => $fetch<Grants>(`/api/vaults/${encodeURIComponent(id)}/grants`).catch(() => ({ users: [], teams: [] }))),
  ])
  users.value = u
  teams.value = tm
  grants.value = Object.fromEntries(ids.map((id, i) => [id, g[i] as Grants]))
}
await load()

// The palette's "Invite people…" opens `/settings/team?invite=1`.
const inviting = ref(admin.value && route.query.invite === '1')
/** Bumped by a new invitation: the Invitations tab lists it. */
const stamp = ref(0)

function onKeydown(event: KeyboardEvent) {
  const i = tabs.value.indexOf(tab.value)
  const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0
  if (!step) return
  event.preventDefault()
  tab.value = tabs.value[(i + step + tabs.value.length) % tabs.value.length]!
  nextTick(() => document.getElementById(`team-tab-${tab.value}`)?.focus())
}
</script>

<template>
  <div class="settings-tabbed">
    <h1>{{ t('settings.team.title') }}</h1>
    <div v-if="!mobile" class="settings-tabs" role="tablist" :aria-label="t('settings.team.title')" @keydown="onKeydown">
      <button
        v-for="k in tabs"
        :id="`team-tab-${k}`"
        :key="k"
        type="button"
        role="tab"
        :aria-selected="tab === k"
        aria-controls="team-panel"
        :tabindex="tab === k ? 0 : -1"
        @click="tab = k"
      >
        {{ tabLabel(k) }}
      </button>
    </div>
    <div id="team-panel" role="tabpanel" :aria-labelledby="`team-tab-${tab}`">
      <SettingsTeamMembers v-if="tab === 'members'" :users="users" :teams="teams" @changed="load" @invite="inviting = true" />
      <SettingsTeamTeams v-else-if="tab === 'teams'" :teams="teams" :grants="grants" :vaults="owned" @changed="load" />
      <SettingsTeamAccess v-else-if="tab === 'access'" :users="users" :teams="teams" :grants="grants" :vaults="owned" :admin="admin" @changed="load" />
      <SettingsTeamInvites v-else :vaults="owned" :stamp="stamp" @invite="inviting = true" />
    </div>
    <div v-if="mobile" class="settings-tabs" role="tablist" :aria-label="t('settings.team.title')" @keydown="onKeydown">
      <button
        v-for="k in tabs"
        :id="`team-tab-${k}`"
        :key="k"
        type="button"
        role="tab"
        :aria-selected="tab === k"
        aria-controls="team-panel"
        :tabindex="tab === k ? 0 : -1"
        @click="tab = k"
      >
        {{ tabLabel(k) }}
      </button>
    </div>
    <SettingsInviteDialog v-if="admin" v-model:open="inviting" :teams="teams" :vaults="owned" :default-vault="vault?.id" @created="stamp++" />
  </div>
</template>
