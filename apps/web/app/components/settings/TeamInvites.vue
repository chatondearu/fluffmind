<script setup lang="ts">
import { FluffmindButton, FluffmindConfirmDialog, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { span, toMillis } from '../../utils/settings'

// Team → Invitations (UI-9, admins): pending links (`GET /api/admin/invitations`) and Revoke.
// The binary keeps a link hashed, so it is copied only when created (Invite people), never
// from this list (owner decision 2026-12-08: the prototype's "Copy link" here is a known gap).
const props = defineProps<{ vaults: { id: string, name: string }[], stamp: number }>()
const emit = defineEmits<{ invite: [] }>()
const { t } = useI18n()
const toast = useToast()
const mobile = useMobile()

interface Invitation { id: number, team: { id: number, name: string } | null, vault: string | null, role: string | null, createdAt: string | number, expiresAt: string | number }
const invitations = ref<Invitation[]>([])
async function load() {
  invitations.value = await $fetch<Invitation[]>('/api/admin/invitations').catch(() => [])
}
watch(() => props.stamp, load, { immediate: true })

function grants(inv: Invitation) {
  const parts: string[] = []
  if (inv.team) parts.push(t('settings.invites.team', { name: inv.team.name }))
  if (inv.vault) parts.push(t('settings.invites.vault', { name: props.vaults.find(v => v.id === inv.vault)?.name ?? inv.vault, role: inv.role ?? '' }))
  return parts.join(' · ')
}
function expires(inv: Invitation) {
  const ms = toMillis(inv.expiresAt)
  if (ms === null) return ''
  const s = span(Date.now(), ms)
  return s.unit === 'now' ? t('settings.time.justNow') : t(`settings.time.in.${s.unit}`, { n: s.n })
}

const revoking = ref<Invitation | null>(null)
const revokeOpen = computed({ get: () => !!revoking.value, set: (open) => { if (!open) revoking.value = null } })
async function revoke(inv: Invitation) {
  try {
    await $fetch(`/api/admin/invitations/${inv.id}`, { method: 'DELETE', body: {} })
    await load()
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
        {{ t('settings.invites.help') }}
      </p>
      <FluffmindButton v-if="!mobile" @click="emit('invite')">
        <span class="i-lucide-plus" aria-hidden="true" />
        {{ t('settings.invite.title') }}
      </FluffmindButton>
    </div>
    <table class="settings-table">
      <thead>
        <tr>
          <th>{{ t('settings.invites.grants') }}</th>
          <th>{{ t('settings.invites.expires') }}</th>
          <th>{{ t('settings.invites.uses') }}</th>
          <th><span class="sr-only">{{ t('settings.actions') }}</span></th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="inv in invitations" :key="inv.id">
          <td>{{ grants(inv) }}</td>
          <td>{{ expires(inv) }}</td>
          <td>{{ t('settings.invites.usesValue', { used: 0, max: 1 }) }}</td>
          <td class="end">
            <FluffmindButton variant="danger" @click="revoking = inv">
              {{ t('settings.invites.revoke') }}
            </FluffmindButton>
          </td>
        </tr>
        <tr v-if="!invitations.length">
          <td colspan="4" class="help">
            {{ t('settings.invites.none') }}
          </td>
        </tr>
      </tbody>
    </table>
    <FluffmindButton v-if="mobile" class="settings-action" @click="emit('invite')">
      <span class="i-lucide-plus" aria-hidden="true" />
      {{ t('settings.invite.title') }}
    </FluffmindButton>
    <FluffmindConfirmDialog
      v-model:open="revokeOpen"
      :title="t('settings.invites.revokeTitle')"
      :description="t('settings.invites.revokeDescription')"
      :confirm-label="t('settings.invites.revoke')"
      :cancel-label="t('dialog.cancel')"
      :close-label="t('common.close')"
      danger
      @confirm="revoking && revoke(revoking)"
    />
  </div>
</template>
