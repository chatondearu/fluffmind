<script setup lang="ts">
import {
  FluffmindButton,
  FluffmindConfirmDialog,
  FluffmindDialog,
  FluffmindIconButton,
  FluffmindMenu,
  FluffmindMenuItem,
  FluffmindMenuSeparator,
  FluffmindSecretBox,
  useToast,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { tagColor } from '../../utils/shell'
import { filterPeople, type Team, type TeamUser } from '../../utils/settings'

// Team → Members (UI-9, admins): the accounts, their teams, Admin / Member, and per person a
// reset-password link, "Sign out everywhere" and disable / enable (R5a + UI-9 routes).
const props = defineProps<{ users: TeamUser[], teams: Team[] }>()
const emit = defineEmits<{ changed: [], invite: [] }>()
const { t } = useI18n()
const toast = useToast()
const mobile = useMobile()

const filter = ref('')
// In the order they joined (account id), as the prototype lists them.
const shown = computed(() => filterPeople([...props.users].sort((a, b) => a.id - b.id), filter.value))
const teamsOf = (user: TeamUser) => props.teams.filter(tm => tm.members.includes(user.id)).map(tm => tm.name)
const userUrl = (id: number) => `/api/admin/users/${id}`

function failed(error: unknown) {
  toast.show((error as { data?: { error?: string } }).data?.error ?? t('settings.saveFailed'), 'error')
}

async function patch(user: TeamUser, body: { admin?: boolean, disabled?: boolean }) {
  try {
    await $fetch(userUrl(user.id), { method: 'PATCH', body })
    emit('changed')
  }
  catch (error) {
    failed(error)
    emit('changed')
  }
}

const resetLink = ref('')
const resetFor = ref('')
const resetOpen = computed({ get: () => !!resetLink.value, set: (open) => { if (!open) resetLink.value = '' } })
async function reset(user: TeamUser) {
  try {
    const { path } = await $fetch<{ path: string }>(`${userUrl(user.id)}/password-link`, { method: 'POST', body: {} })
    resetFor.value = user.name
    resetLink.value = `${window.location.origin}${path}`
  }
  catch (error) {
    failed(error)
  }
}

async function signOut(user: TeamUser) {
  try {
    await $fetch(`${userUrl(user.id)}/sign-out`, { method: 'POST', body: {} })
    toast.show(t('settings.members.signedOut', { name: user.name }))
  }
  catch (error) {
    failed(error)
  }
}

const disabling = ref<TeamUser | null>(null)
const disableOpen = computed({ get: () => !!disabling.value, set: (open) => { if (!open) disabling.value = null } })
</script>

<template>
  <div>
    <div class="settings-toolbar">
      <input v-model="filter" class="settings-input settings-filter" type="text" :placeholder="t('settings.members.filter')" :aria-label="t('settings.members.filter')">
      <FluffmindButton v-if="!mobile" @click="emit('invite')">
        <span class="i-lucide-plus" aria-hidden="true" />
        {{ t('settings.invite.title') }}
      </FluffmindButton>
    </div>
    <table class="settings-table">
      <thead>
        <tr>
          <th>{{ t('settings.members.name') }}</th>
          <th>{{ t('settings.members.email') }}</th>
          <th>{{ t('settings.team.teams') }}</th>
          <th>{{ t('settings.members.role') }}</th>
          <th><span class="sr-only">{{ t('settings.actions') }}</span></th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="user in shown" :key="user.id" :class="{ disabled: user.disabled }">
          <td>
            <span v-if="user.disabled" class="badge">{{ t('settings.members.disabled') }}</span>
            {{ user.name }}
          </td>
          <td>{{ user.email }}</td>
          <td>
            <span v-if="teamsOf(user).length" class="tags">
              <span v-for="name in teamsOf(user)" :key="name" class="tag" :data-c="tagColor(name)">{{ name }}</span>
            </span>
            <span v-else aria-hidden="true">—</span>
          </td>
          <td>
            <select
              class="settings-select"
              :value="user.admin ? 'Admin' : 'Member'"
              :aria-label="t('settings.members.roleOf', { name: user.name })"
              @change="patch(user, { admin: ($event.target as HTMLSelectElement).value === 'Admin' })"
            >
              <option value="Admin">
                {{ t('settings.members.admin') }}
              </option>
              <option value="Member">
                {{ t('settings.members.member') }}
              </option>
            </select>
          </td>
          <td class="end">
            <FluffmindMenu :label="t('settings.members.actions')" align="end">
              <template #trigger>
                <FluffmindIconButton :label="t('settings.members.moreFor', { name: user.name })">
                  <span class="i-lucide-ellipsis" aria-hidden="true" />
                </FluffmindIconButton>
              </template>
              <FluffmindMenuItem icon="i-lucide-key-round" @select="reset(user)">
                {{ t('settings.members.resetLink') }}
              </FluffmindMenuItem>
              <FluffmindMenuItem icon="i-lucide-log-out" @select="signOut(user)">
                {{ t('settings.members.signOutEverywhere') }}
              </FluffmindMenuItem>
              <FluffmindMenuSeparator />
              <FluffmindMenuItem v-if="user.disabled" icon="i-lucide-user-check" @select="patch(user, { disabled: false })">
                {{ t('settings.members.enable') }}
              </FluffmindMenuItem>
              <FluffmindMenuItem v-else icon="i-lucide-user-x" danger @select="disabling = user">
                {{ t('settings.members.disable') }}
              </FluffmindMenuItem>
            </FluffmindMenu>
          </td>
        </tr>
      </tbody>
    </table>
    <FluffmindButton v-if="mobile" class="settings-action" @click="emit('invite')">
      <span class="i-lucide-plus" aria-hidden="true" />
      {{ t('settings.invite.title') }}
    </FluffmindButton>

    <FluffmindConfirmDialog
      v-model:open="disableOpen"
      :title="t('settings.members.disableTitle', { name: disabling?.name ?? '' })"
      :description="t('settings.members.disableDescription')"
      :confirm-label="t('settings.members.disable')"
      :cancel-label="t('dialog.cancel')"
      :close-label="t('common.close')"
      danger
      @confirm="disabling && patch(disabling, { disabled: true })"
    />
    <FluffmindDialog v-model:open="resetOpen" :title="t('settings.members.resetTitle', { name: resetFor })" :close-label="t('common.close')">
      <p class="help">
        {{ t('settings.members.resetHelp') }}
      </p>
      <FluffmindSecretBox
        :value="resetLink"
        :copy-label="t('settings.members.copyReset')"
        :copied-message="t('settings.members.resetCopied')"
        :copy-failed-message="t('common.copyFailed')"
      />
    </FluffmindDialog>
  </div>
</template>
