<script setup lang="ts">
import { FluffmindButton, FluffmindCheckbox, FluffmindDialog, FluffmindSecretBox } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

// "Invite people" (UI-9, prototype inviteDialog): an admin's single-use link
// (`POST /api/admin/invitations`) into a team, a vault, or both. Nothing is emailed: the link
// is shown here, once (the binary stores it hashed), to copy by hand.
const props = defineProps<{
  teams: { id: number, name: string }[]
  vaults: { id: string, name: string }[]
  /** Preselected: the vault the settings show. */
  defaultVault?: string
}>()
const emit = defineEmits<{ created: [] }>()
const open = defineModel<boolean>('open', { default: false })
const { t } = useI18n()
const ROLES = ['read', 'write', 'owner'] as const

const team = ref('')
const vault = ref('')
const role = ref('write')
const hours = ref('168')
const link = ref('')
const error = ref('')
watch(open, (isOpen) => {
  if (!isOpen) return
  team.value = ''
  vault.value = props.vaults.some(v => v.id === props.defaultVault) ? props.defaultVault! : ''
  role.value = 'write'
  hours.value = '168'
  link.value = ''
  error.value = ''
})

async function create() {
  if (link.value) return
  error.value = ''
  if (!team.value && !vault.value) {
    error.value = t('settings.invite.needOne')
    return
  }
  try {
    const res = await $fetch<{ path: string }>('/api/admin/invitations', {
      method: 'POST',
      body: {
        team: team.value ? Number(team.value) : null,
        vault: vault.value || null,
        ...(vault.value ? { role: role.value } : {}),
        expiresInHours: Number(hours.value),
      },
    })
    link.value = `${window.location.origin}${res.path}`
    emit('created')
  }
  catch (e) {
    error.value = (e as { data?: { error?: string } }).data?.error ?? t('settings.saveFailed')
  }
}
</script>

<template>
  <FluffmindDialog v-model:open="open" :title="t('settings.invite.title')" :close-label="t('common.dismiss')" @submit="create">
    <div class="field">
      <label for="invite-team" class="setting-title">{{ t('settings.invite.team') }}</label>
      <select id="invite-team" v-model="team" class="settings-select" :disabled="!!link">
        <option value="">
          {{ t('settings.invite.noTeam') }}
        </option>
        <option v-for="tm in props.teams" :key="tm.id" :value="String(tm.id)">
          {{ tm.name }}
        </option>
      </select>
    </div>
    <div class="field">
      <label for="invite-vault" class="setting-title">{{ t('settings.invite.vault') }}</label>
      <div class="flex gap-2">
        <select id="invite-vault" v-model="vault" class="settings-select" :disabled="!!link">
          <option value="">
            {{ t('settings.invite.noVault') }}
          </option>
          <option v-for="v in props.vaults" :key="v.id" :value="v.id">
            {{ v.name }}
          </option>
        </select>
        <select v-model="role" class="settings-select w-auto" :aria-label="t('settings.invite.access')" :disabled="!!link || !vault">
          <option v-for="r in ROLES" :key="r" :value="r">
            {{ t(`settings.roles.${r}`) }}
          </option>
        </select>
      </div>
    </div>
    <div class="field">
      <label for="invite-expiry" class="setting-title">{{ t('settings.invite.expires') }}</label>
      <select id="invite-expiry" v-model="hours" class="settings-select" :disabled="!!link">
        <option value="24">
          {{ t('settings.invite.in24h') }}
        </option>
        <option value="168">
          {{ t('settings.invite.in7d') }}
        </option>
      </select>
    </div>
    <FluffmindCheckbox :model-value="true" disabled :label="t('settings.invite.singleUse')" :help="t('settings.invite.singleUseHelp')" />
    <p v-if="error" class="m-0 text-caption text-error" role="alert">
      {{ error }}
    </p>
    <template v-if="link">
      <p class="help">
        {{ t('settings.invite.sendIt') }}
      </p>
      <FluffmindSecretBox
        :value="link"
        :copy-label="t('settings.invite.copy')"
        :copied-message="t('common.copied', { value: link })"
        :copy-failed-message="t('common.copyFailed')"
      />
    </template>
    <template #actions>
      <FluffmindButton variant="secondary" @click="open = false">
        {{ t('common.close') }}
      </FluffmindButton>
      <FluffmindButton v-if="!link" type="submit">
        {{ t('settings.invite.create') }}
      </FluffmindButton>
    </template>
  </FluffmindDialog>
</template>
