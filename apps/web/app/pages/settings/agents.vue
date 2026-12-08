<script setup lang="ts">
import { FluffmindButton, FluffmindCheckbox, FluffmindConfirmDialog, FluffmindDialog, FluffmindRadioGroup, FluffmindSecretBox, FluffmindTextField, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { isoDay, span, toMillis } from '../../utils/settings'

// Settings → Agents (UI-9, prototype agentsHtml): the MCP endpoint and the vault's agent
// tokens on the R6 API (vault owners; the gate answers 403 below). A new token's secret is
// shown once, in the dialog, never in a toast (a live region would read it out).
const { t } = useI18n()
const toast = useToast()
const mobile = useMobile()
const { vault } = await useSettings()

interface Token { id: string, name: string, scope: 'read' | 'write', createdAt: string, lastUsedAt: string | null, revokedAt: string | null }
const id = computed(() => vault.value?.id ?? '')
const owner = computed(() => vault.value?.role === 'owner')
const api = (path = '') => `/api/vaults/${encodeURIComponent(id.value)}/agent${path}`
// The token names the vault; `?vault=` (ignored by the binary) says which one, as the prototype.
const endpoint = computed(() => `${window.location.origin}/api/mcp?vault=${encodeURIComponent(id.value)}`)
// Command names, not words to translate.
const ENV = { url: 'FLUFFMIND_URL', token: 'FLUFFMIND_TOKEN' }

const state = ref<{ agentEnabled: boolean, tokens: Token[] } | null>(owner.value
  ? await $fetch<{ agentEnabled: boolean, tokens: Token[] }>(api()).catch(() => null)
  : null)
const tokens = computed(() => (state.value?.tokens ?? []).filter(tok => !tok.revokedAt))

const now = Date.now()
function lastUsed(value: string | null) {
  const ms = toMillis(value)
  if (ms === null) return t('settings.agents.never')
  const s = span(ms, now)
  return s.unit === 'now' ? t('settings.time.justNow') : t(`settings.time.ago.${s.unit}`, { n: s.n })
}

async function setEnabled(agentEnabled: boolean) {
  try {
    state.value = await $fetch(api(), { method: 'PATCH', body: { agentEnabled } })
  }
  catch {
    toast.show(t('settings.saveFailed'), 'error')
  }
}

const revoking = ref<Token | null>(null)
const revokeOpen = computed({ get: () => !!revoking.value, set: (open) => { if (!open) revoking.value = null } })
async function revoke(token: Token) {
  try {
    await $fetch(api(`/tokens/${encodeURIComponent(token.id)}`), { method: 'DELETE', body: {} })
    if (state.value) state.value.tokens = state.value.tokens.filter(tok => tok.id !== token.id)
    toast.show(t('settings.agents.revoked', { name: token.name }))
  }
  catch {
    toast.show(t('settings.saveFailed'), 'error')
  }
}

const creating = ref(false)
const newName = ref('')
const newScope = ref<'read' | 'write'>('read')
const secret = ref('')
const nameError = ref('')
watch(creating, (open) => {
  // The secret leaves memory with the dialog: it is shown once.
  secret.value = ''
  if (!open) return
  newName.value = ''
  newScope.value = 'read'
  nameError.value = ''
})
async function create() {
  if (secret.value) {
    creating.value = false
    return
  }
  const name = newName.value.trim()
  if (!name) {
    nameError.value = t('settings.agents.nameRequired')
    return
  }
  try {
    const row = await $fetch<Token & { token: string }>(api('/tokens'), { method: 'POST', body: { name, scope: newScope.value } })
    const { token, ...rest } = row
    secret.value = token
    state.value?.tokens.push(rest)
  }
  catch (error) {
    toast.show((error as { data?: { error?: string } }).data?.error ?? t('settings.saveFailed'), 'error')
  }
}
</script>

<template>
  <div>
    <h1>{{ t('settings.agents.title') }}</h1>
    <p class="help">
      {{ t('settings.agents.intro') }}
    </p>
    <div class="field" :style="{ marginTop: 'var(--fm-space-md)' }">
      <span class="setting-title">{{ t('settings.agents.endpoint') }}</span>
      <FluffmindSecretBox
        :value="endpoint"
        :copy-label="t('settings.agents.copyEndpoint')"
        :copied-message="t('common.copied', { value: endpoint })"
        :copy-failed-message="t('common.copyFailed')"
      />
    </div>

    <p v-if="!owner" class="help settings-notice">
      {{ t('settings.agents.ownerOnly') }}
    </p>
    <p v-else-if="!state" class="help settings-notice">
      {{ t('settings.loadFailed') }}
    </p>
    <template v-else>
      <div class="settings-toolbar">
        <h2>{{ t('settings.agents.tokens', { name: vault?.name ?? id }) }}</h2>
        <FluffmindButton v-if="!mobile" :disabled="!state.agentEnabled" @click="creating = true">
          <span class="i-lucide-plus" aria-hidden="true" />
          {{ t('settings.agents.create') }}
        </FluffmindButton>
      </div>
      <table class="settings-table">
        <thead>
          <tr>
            <th>{{ t('settings.agents.name') }}</th>
            <th>{{ t('settings.agents.scope') }}</th>
            <th>{{ t('settings.agents.created') }}</th>
            <th>{{ t('settings.agents.lastUsed') }}</th>
            <th><span class="sr-only">{{ t('settings.actions') }}</span></th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="token in tokens" :key="token.id">
            <td>{{ token.name }}</td>
            <td><span class="tag" :data-c="token.scope === 'write' ? 'orange' : 'blue'">{{ token.scope }}</span></td>
            <td>{{ isoDay(toMillis(token.createdAt) ?? now) }}</td>
            <td>{{ lastUsed(token.lastUsedAt) }}</td>
            <td class="end">
              <FluffmindButton variant="danger" @click="revoking = token">
                {{ t('settings.agents.revoke') }}
              </FluffmindButton>
            </td>
          </tr>
          <tr v-if="!tokens.length">
            <td colspan="5" class="help">
              {{ t('settings.agents.none') }}
            </td>
          </tr>
        </tbody>
      </table>
      <FluffmindButton v-if="mobile" class="settings-action" :disabled="!state.agentEnabled" @click="creating = true">
        <span class="i-lucide-plus" aria-hidden="true" />
        {{ t('settings.agents.create') }}
      </FluffmindButton>
      <p v-if="!state.agentEnabled" class="help">
        {{ t('settings.agents.offHelp') }}
      </p>
      <!-- Under the table, so the prototype's endpoint → tokens order stays on top. -->
      <div :style="{ marginTop: 'var(--fm-space-lg)' }">
        <FluffmindCheckbox
          :model-value="state.agentEnabled"
          :label="t('settings.agents.enable', { name: vault?.name ?? id })"
          :help="t('settings.agents.enableHelp')"
          @update:model-value="setEnabled"
        />
      </div>
    </template>
    <p class="help" :style="{ marginTop: 'var(--fm-space-md)' }">
      {{ t('settings.agents.cli', { url: ENV.url, token: ENV.token }) }}
    </p>

    <FluffmindConfirmDialog
      v-model:open="revokeOpen"
      :title="t('settings.agents.revokeTitle')"
      :description="t('settings.agents.revokeDescription', { name: revoking?.name ?? '' })"
      :confirm-label="t('settings.agents.revoke')"
      :cancel-label="t('dialog.cancel')"
      :close-label="t('common.close')"
      danger
      @confirm="revoking && revoke(revoking)"
    />

    <FluffmindDialog v-model:open="creating" :title="t('settings.agents.createTitle')" :close-label="t('common.dismiss')" @submit="create">
      <FluffmindTextField v-model="newName" :label="t('settings.agents.name')" :placeholder="t('settings.agents.namePlaceholder')" :error="nameError" :disabled="!!secret" />
      <FluffmindRadioGroup
        v-model="newScope"
        :label="t('settings.agents.scope')"
        :disabled="!!secret"
        :options="[{ value: 'read', label: t('settings.agents.scopeRead') }, { value: 'write', label: t('settings.agents.scopeWrite') }]"
      />
      <template v-if="secret">
        <p class="help">
          {{ t('settings.agents.secretOnce') }}
        </p>
        <FluffmindSecretBox
          :value="secret"
          :copy-label="t('settings.agents.copyToken')"
          :copied-message="t('settings.agents.tokenCopied')"
          :copy-failed-message="t('common.copyFailed')"
        />
      </template>
      <template #actions>
        <FluffmindButton variant="secondary" @click="creating = false">
          {{ t('common.close') }}
        </FluffmindButton>
        <FluffmindButton v-if="!secret" type="submit">
          {{ t('dialog.create') }}
        </FluffmindButton>
      </template>
    </FluffmindDialog>
  </div>
</template>
