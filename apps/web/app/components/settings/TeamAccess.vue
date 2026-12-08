<script setup lang="ts">
import { FluffmindButton, FluffmindConfirmDialog, FluffmindDialog, FluffmindSecretBox, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { tagColor } from '../../utils/shell'
import type { Grants, Role, Team, TeamUser } from '../../utils/settings'

// Team → Vault access (UI-9): a vault's grants (`/api/vaults/{vault}/grants`, its owners and
// admins). Admins add a team or a person; an owner who is not an admin, who cannot list the
// accounts, invites someone onto the vault with a link instead.
const props = defineProps<{
  users: TeamUser[]
  teams: Team[]
  grants: Record<string, Grants>
  vaults: { id: string, name: string }[]
  admin: boolean
}>()
const emit = defineEmits<{ changed: [] }>()
const { t } = useI18n()
const toast = useToast()
const ROLES: Role[] = ['read', 'write', 'owner']

const vault = ref(props.vaults[0]?.id ?? '')
type Row = { kind: 'teams' | 'users', id: number, who: string, role: Role }
const rows = computed<Row[]>(() => {
  const g = props.grants[vault.value]
  if (!g) return []
  return [
    ...g.teams.map(x => ({ kind: 'teams' as const, id: x.id, who: x.name, role: x.role })),
    ...g.users.map(x => ({ kind: 'users' as const, id: x.id, who: x.name, role: x.role })),
  ]
})
const grantUrl = (row: { kind: string, id: number }) => `/api/vaults/${encodeURIComponent(vault.value)}/grants/${row.kind}/${row.id}`

async function setRole(row: { kind: string, id: number }, role: string) {
  try {
    await $fetch(grantUrl(row), { method: 'PUT', body: { role } })
  }
  catch (error) {
    toast.show((error as { data?: { error?: string } }).data?.error ?? t('settings.saveFailed'), 'error')
  }
  emit('changed')
}

const removing = ref<Row | null>(null)
const removeOpen = computed({ get: () => !!removing.value, set: (open) => { if (!open) removing.value = null } })
async function remove(row: Row) {
  try {
    await $fetch(grantUrl(row), { method: 'DELETE', body: {} })
  }
  catch {
    toast.show(t('settings.saveFailed'), 'error')
  }
  emit('changed')
}

// Add: a team or a person (admins), or a vault invitation link (owners).
const adding = ref(false)
const who = ref('')
const role = ref<Role>('write')
const link = ref('')
const error = ref('')
watch(adding, () => {
  who.value = ''
  role.value = 'write'
  link.value = ''
  error.value = ''
})
async function add() {
  if (link.value) return
  error.value = ''
  try {
    if (props.admin) {
      const [kind, id] = who.value.split(':')
      if (!kind || !id) {
        error.value = t('settings.access.pickWho')
        return
      }
      await $fetch(grantUrl({ kind, id: Number(id) }), { method: 'PUT', body: { role: role.value } })
      adding.value = false
      emit('changed')
    }
    else {
      const res = await $fetch<{ path: string }>(`/api/vaults/${encodeURIComponent(vault.value)}/invitations`, { method: 'POST', body: { role: role.value } })
      link.value = `${window.location.origin}${res.path}`
    }
  }
  catch (e) {
    error.value = (e as { data?: { error?: string } }).data?.error ?? t('settings.saveFailed')
  }
}
</script>

<template>
  <div>
    <div class="field">
      <label for="access-vault" class="setting-title">{{ t('settings.access.vault') }}</label>
      <select id="access-vault" v-model="vault" class="settings-select">
        <option v-for="v in vaults" :key="v.id" :value="v.id">
          {{ v.name }}
        </option>
      </select>
    </div>
    <table class="settings-table">
      <thead>
        <tr>
          <th>{{ t('settings.access.who') }}</th>
          <th>{{ t('settings.access.access') }}</th>
          <th><span class="sr-only">{{ t('settings.actions') }}</span></th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="row in rows" :key="`${row.kind}:${row.id}`">
          <td>
            <template v-if="row.kind === 'teams'">
              <span class="tag" :data-c="tagColor(row.who)">{{ row.who }}</span>
              {{ t('settings.access.teamSuffix') }}
            </template>
            <template v-else>
              {{ row.who }}
            </template>
          </td>
          <td>
            <select class="settings-select" :value="row.role" :aria-label="t('settings.access.accessFor', { who: row.who })" @change="setRole(row, ($event.target as HTMLSelectElement).value)">
              <option v-for="r in ROLES" :key="r" :value="r">
                {{ t(`settings.roles.${r}`) }}
              </option>
            </select>
          </td>
          <td class="end">
            <FluffmindButton variant="danger" @click="removing = row">
              {{ t('settings.access.remove') }}
            </FluffmindButton>
          </td>
        </tr>
        <tr v-if="!rows.length">
          <td colspan="3" class="help">
            {{ t('settings.access.none') }}
          </td>
        </tr>
      </tbody>
    </table>
    <FluffmindButton variant="ghost" :style="{ marginTop: 'var(--fm-space-xs)' }" @click="adding = true">
      <span class="i-lucide-plus" aria-hidden="true" />
      {{ admin ? t('settings.access.add') : t('settings.access.invite') }}
    </FluffmindButton>
    <p class="help">
      {{ t('settings.access.legend') }}
    </p>

    <FluffmindConfirmDialog
      v-model:open="removeOpen"
      :title="t('settings.access.removeTitle', { who: removing?.who ?? '' })"
      :description="t('settings.access.removeDescription')"
      :confirm-label="t('settings.access.remove')"
      :cancel-label="t('dialog.cancel')"
      :close-label="t('common.close')"
      danger
      @confirm="removing && remove(removing)"
    />
    <FluffmindDialog v-model:open="adding" :title="admin ? t('settings.access.add') : t('settings.access.invite')" :close-label="t('common.dismiss')" @submit="add">
      <div v-if="admin" class="field">
        <label for="access-who" class="setting-title">{{ t('settings.access.who') }}</label>
        <select id="access-who" v-model="who" class="settings-select">
          <option value="" disabled>
            {{ t('settings.access.pickWho') }}
          </option>
          <optgroup :label="t('settings.team.teams')">
            <option v-for="tm in teams" :key="tm.id" :value="`teams:${tm.id}`">
              {{ tm.name }}
            </option>
          </optgroup>
          <optgroup :label="t('settings.team.members')">
            <option v-for="u in users" :key="u.id" :value="`users:${u.id}`">
              {{ u.name }}
            </option>
          </optgroup>
        </select>
      </div>
      <div class="field">
        <label for="access-role" class="setting-title">{{ t('settings.access.access') }}</label>
        <select id="access-role" v-model="role" class="settings-select" :disabled="!!link">
          <option v-for="r in ROLES" :key="r" :value="r">
            {{ t(`settings.roles.${r}`) }}
          </option>
        </select>
      </div>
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
        <FluffmindButton variant="secondary" @click="adding = false">
          {{ t('common.close') }}
        </FluffmindButton>
        <FluffmindButton v-if="!link" type="submit">
          {{ admin ? t('settings.access.addAction') : t('settings.invite.create') }}
        </FluffmindButton>
      </template>
    </FluffmindDialog>
  </div>
</template>
