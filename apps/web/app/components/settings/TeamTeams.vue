<script setup lang="ts">
import { FluffmindButton, FluffmindConfirmDialog, FluffmindDialog, FluffmindTextField, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { tagColor } from '../../utils/shell'
import { type Grants, type Team, vaultsOfTeam } from '../../utils/settings'

// Team → Teams (UI-9, admins): each team with its member count and the vaults it is granted
// (from the vaults' grants), New team and Delete team (R5a `/api/admin/teams`).
const props = defineProps<{ teams: Team[], grants: Record<string, Grants>, vaults: { id: string, name: string }[] }>()
const emit = defineEmits<{ changed: [] }>()
const { t } = useI18n()
const toast = useToast()
const mobile = useMobile()

const vaultNames = (team: Team) => vaultsOfTeam(team.id, props.grants, props.vaults.map(v => v.id))
  .map(id => props.vaults.find(v => v.id === id)?.name ?? id)

const creating = ref(false)
const name = ref('')
const error = ref('')
watch(creating, () => {
  name.value = ''
  error.value = ''
})
async function create() {
  const label = name.value.trim()
  if (!label) {
    error.value = t('settings.teams.nameRequired')
    return
  }
  try {
    await $fetch('/api/admin/teams', { method: 'POST', body: { name: label } })
    creating.value = false
    emit('changed')
  }
  catch (e) {
    error.value = (e as { data?: { error?: string } }).data?.error ?? t('settings.saveFailed')
  }
}

const deleting = ref<Team | null>(null)
const deleteOpen = computed({ get: () => !!deleting.value, set: (open) => { if (!open) deleting.value = null } })
async function remove(team: Team) {
  try {
    await $fetch(`/api/admin/teams/${team.id}`, { method: 'DELETE', body: {} })
    emit('changed')
  }
  catch {
    toast.show(t('settings.saveFailed'), 'error')
  }
}
</script>

<template>
  <div>
    <div class="settings-toolbar">
      <p class="help">
        {{ t('settings.teams.help') }}
      </p>
      <FluffmindButton v-if="!mobile" @click="creating = true">
        <span class="i-lucide-plus" aria-hidden="true" />
        {{ t('settings.teams.new') }}
      </FluffmindButton>
    </div>
    <table class="settings-table">
      <thead>
        <tr>
          <th>{{ t('settings.teams.team') }}</th>
          <th>{{ t('settings.team.members') }}</th>
          <th>{{ t('settings.teams.vaults') }}</th>
          <th><span class="sr-only">{{ t('settings.actions') }}</span></th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="team in teams" :key="team.id">
          <td><span class="tag" :data-c="tagColor(team.name)">{{ team.name }}</span></td>
          <td>{{ team.members.length }}</td>
          <td>{{ vaultNames(team).join(', ') || '—' }}</td>
          <td class="end">
            <FluffmindButton variant="danger" :aria-label="t('settings.teams.deleteNamed', { name: team.name })" @click="deleting = team">
              {{ t('settings.teams.delete') }}
            </FluffmindButton>
          </td>
        </tr>
      </tbody>
    </table>
    <FluffmindButton v-if="mobile" class="settings-action" @click="creating = true">
      <span class="i-lucide-plus" aria-hidden="true" />
      {{ t('settings.teams.new') }}
    </FluffmindButton>

    <FluffmindDialog v-model:open="creating" :title="t('settings.teams.new')" :close-label="t('common.close')" @submit="create">
      <FluffmindTextField v-model="name" :label="t('settings.teams.name')" :error="error" />
      <template #actions>
        <FluffmindButton variant="secondary" @click="creating = false">
          {{ t('dialog.cancel') }}
        </FluffmindButton>
        <FluffmindButton type="submit">
          {{ t('dialog.create') }}
        </FluffmindButton>
      </template>
    </FluffmindDialog>
    <FluffmindConfirmDialog
      v-model:open="deleteOpen"
      :title="t('settings.teams.deleteTitle', { name: deleting?.name ?? '' })"
      :description="t('settings.teams.deleteDescription')"
      :confirm-label="t('settings.teams.delete')"
      :cancel-label="t('dialog.cancel')"
      :close-label="t('common.close')"
      danger
      @confirm="deleting && remove(deleting)"
    />
  </div>
</template>
