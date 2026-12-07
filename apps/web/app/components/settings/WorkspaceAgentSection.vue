<script setup lang="ts">
import {
  FluffmindButton,
  FluffmindCard,
  FluffmindCheckbox,
  FluffmindChip,
  FluffmindConfirmDialog,
  FluffmindSecretBox,
  FluffmindSelect,
  FluffmindTextField,
  useToast,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

interface AgentTokenRow {
  id: string
  name: string
  scope: 'read' | 'write'
  tokenPrefix: string
  createdAt: string
  lastUsedAt: string | null
  revokedAt: string | null
}

const props = withDefaults(defineProps<{
  workspaceId: string
  canManage?: boolean
}>(), {
  canManage: true,
})

const { t, locale } = useI18n()

// Identifiers shown in <code>: never translated.
const code = {
  databaseUrl: 'DATABASE_URL',
  authDisabled: 'AUTH_DISABLED',
  trueValue: 'true',
  skillPath: 'skills/fluffmind/SKILL.md',
}

const agentEnabled = ref(false)
const agentTokens = ref<AgentTokenRow[]>([])
const agentLoading = ref(false)
const agentSaving = ref(false)
const agentCreating = ref(false)
const agentNewName = ref('')
const agentNewScope = ref<'read' | 'write'>('write')
const agentCreatedSecret = ref<string | null>(null)
const agentError = ref<string | null>(null)
const agentSuccess = ref<string | null>(null)

const agentScopeOptions = computed(() => [
  { value: 'read' as const, label: t('settings.agent.scopeRead') },
  { value: 'write' as const, label: t('settings.agent.scopeWrite') },
])

const agentEndpointUrl = computed(() => {
  if (!import.meta.client)
    return '/api/mcp'
  return `${window.location.origin}/api/mcp`
})

const agentTokenSample = computed(() => agentCreatedSecret.value || 'fm_agent_<your-token>')

const agentCursorSnippet = computed(() => {
  return JSON.stringify({
    mcpServers: {
      fluffmind: {
        url: agentEndpointUrl.value,
        headers: {
          Authorization: `Bearer ${agentTokenSample.value}`,
        },
      },
    },
  }, null, 2)
})

const agentCliSnippet = computed(() => {
  const host = !import.meta.client
    ? 'https://<host>'
    : window.location.origin
  return [
    `export FLUFFMIND_URL=${host}`,
    `export FLUFFMIND_TOKEN=${agentTokenSample.value}`,
    'fluffmind whoami',
  ].join('\n')
})

const activeAgentTokens = computed(() => agentTokens.value.filter(token => !token.revokedAt))

function formatDate(value: string | null): string {
  if (!value)
    return t('settings.agent.unknownDate')
  const date = new Date(value)
  if (Number.isNaN(date.getTime()))
    return t('settings.agent.unknownDate')
  return new Intl.DateTimeFormat(locale.value, { dateStyle: 'medium', timeStyle: 'short' }).format(date)
}

async function loadAgentState(): Promise<void> {
  if (!props.canManage) {
    agentEnabled.value = false
    agentTokens.value = []
    return
  }

  agentLoading.value = true
  agentError.value = null
  try {
    const response = await $fetch<{ agentEnabled: boolean, tokens: AgentTokenRow[] }>('/api/workspaces/agent', {
      query: { workspaceId: props.workspaceId },
    })
    agentEnabled.value = Boolean(response.agentEnabled)
    agentTokens.value = Array.isArray(response.tokens) ? response.tokens : []
  }
  catch (error) {
    const asRecordError = error as { data?: { message?: string }, message?: string }
    agentError.value = asRecordError.data?.message || asRecordError.message || t('settings.agent.loadError')
  }
  finally {
    agentLoading.value = false
  }
}

async function toggleAgentEnabled(next: boolean): Promise<void> {
  if (!props.canManage)
    return

  agentSaving.value = true
  agentError.value = null
  agentSuccess.value = null
  try {
    const response = await $fetch<{ agentEnabled: boolean, tokens: AgentTokenRow[] }>('/api/workspaces/agent', {
      method: 'PATCH',
      body: { agentEnabled: next, workspaceId: props.workspaceId },
    })
    agentEnabled.value = Boolean(response.agentEnabled)
    agentTokens.value = Array.isArray(response.tokens) ? response.tokens : []
    agentSuccess.value = next ? t('settings.agent.enabledSuccess') : t('settings.agent.disabledSuccess')
  }
  catch (error) {
    const asRecordError = error as { data?: { message?: string }, message?: string }
    agentError.value = asRecordError.data?.message || asRecordError.message || t('settings.agent.updateError')
  }
  finally {
    agentSaving.value = false
  }
}

async function createAgentToken(): Promise<void> {
  if (!props.canManage)
    return

  agentCreating.value = true
  agentError.value = null
  agentSuccess.value = null
  agentCreatedSecret.value = null
  try {
    const response = await $fetch<AgentTokenRow & { token: string }>('/api/workspaces/agent/tokens', {
      method: 'POST',
      body: {
        name: agentNewName.value.trim(),
        scope: agentNewScope.value,
        workspaceId: props.workspaceId,
      },
    })
    agentCreatedSecret.value = response.token
    agentNewName.value = ''
    agentNewScope.value = 'write'
    agentSuccess.value = t('settings.agent.tokenCreated')
    await loadAgentState()
  }
  catch (error) {
    const asRecordError = error as { data?: { message?: string }, message?: string }
    agentError.value = asRecordError.data?.message || asRecordError.message || t('settings.agent.createError')
  }
  finally {
    agentCreating.value = false
  }
}

async function revokeAgentToken(tokenId: string): Promise<void> {
  if (!props.canManage)
    return

  agentError.value = null
  agentSuccess.value = null
  try {
    await $fetch(`/api/workspaces/agent/tokens/${tokenId}`, {
      method: 'DELETE',
      query: { workspaceId: props.workspaceId },
    })
    agentSuccess.value = t('settings.agent.tokenRevoked')
    await loadAgentState()
  }
  catch (error) {
    const asRecordError = error as { data?: { message?: string }, message?: string }
    agentError.value = asRecordError.data?.message || asRecordError.message || t('settings.agent.revokeError')
  }
}

const { copy } = useToast()
const revokeTarget = ref<AgentTokenRow | null>(null)
const revokeOpen = computed({
  get: () => revokeTarget.value !== null,
  set: (open: boolean) => {
    if (!open)
      revokeTarget.value = null
  },
})

watch(() => props.workspaceId, () => {
  void loadAgentState()
}, { immediate: true })
</script>

<template>
  <FluffmindCard padding="lg" class="mb-6">
    <div class="mb-4 flex flex-wrap items-center justify-between gap-2">
      <h2 class="md3-title-md">
        {{ t('settings.agent.title') }}
      </h2>
      <FluffmindChip variant="outlined">
        {{ agentEnabled ? t('settings.agent.enabled') : t('settings.agent.disabled') }}
      </FluffmindChip>
    </div>

    <i18n-t keypath="settings.agent.endpointIntro" tag="p" class="mb-4 md3-body-md text-on-surface-variant">
      <template #url>
        <code class="text-primary">{{ agentEndpointUrl }}</code>
      </template>
      <template #databaseUrl>
        <code>{{ code.databaseUrl }}</code>
      </template>
      <template #authDisabled>
        <code>{{ code.authDisabled }}</code>
      </template>
      <template #trueValue>
        <code>{{ code.trueValue }}</code>
      </template>
    </i18n-t>

    <FluffmindCheckbox
      :model-value="agentEnabled"
      :disabled="!canManage || agentSaving || agentLoading"
      @update:model-value="toggleAgentEnabled"
    >
      {{ t('settings.agent.enableCheckbox') }}
    </FluffmindCheckbox>

    <section v-if="agentEnabled && canManage" class="mt-6 rounded-xl bg-surface-container-low p-4">
      <h3 class="md3-title-sm">
        {{ t('settings.agent.createTitle') }}
      </h3>
      <div class="mt-4 grid gap-4 md:grid-cols-[1fr_auto_auto]">
        <FluffmindTextField
          v-model="agentNewName"
          :label="t('settings.agent.nameLabel')"
          :placeholder="t('settings.agent.namePlaceholder')"
        />
        <FluffmindSelect
          v-model="agentNewScope"
          :label="t('settings.agent.scopeLabel')"
          :options="agentScopeOptions"
        />
        <div class="flex items-end">
          <FluffmindButton
            :disabled="agentCreating || !agentNewName.trim()"
            @click="createAgentToken"
          >
            {{ agentCreating ? t('settings.agent.creating') : t('settings.agent.create') }}
          </FluffmindButton>
        </div>
      </div>

      <div v-if="agentCreatedSecret" class="mt-4">
        <p class="mb-1 md3-body-md">
          {{ t('settings.agent.secretOnce') }}
        </p>
        <FluffmindSecretBox
          :value="agentCreatedSecret"
          :copy-label="t('settings.agent.copySecret')"
          :copied-message="t('common.copied', { value: agentCreatedSecret })"
          :copy-failed-message="t('common.copyFailed')"
        />

        <p class="mt-4 md3-label-lg">
          {{ t('settings.agent.cursorExample') }}
        </p>
        <pre class="mt-2 overflow-x-auto rounded-lg bg-surface p-3 md3-body-sm">{{ agentCursorSnippet }}</pre>
        <FluffmindButton
          variant="secondary"
          size="sm"
          class="mt-2"
          @click="copy(agentCursorSnippet, t('settings.agent.cursorSnippetCopied'), t('settings.agent.copyError'))"
        >
          {{ t('settings.agent.copySnippet') }}
        </FluffmindButton>

        <p class="mt-4 md3-label-lg">
          {{ t('settings.agent.cliExample') }}
        </p>
        <pre class="mt-2 overflow-x-auto rounded-lg bg-surface p-3 md3-body-sm">{{ agentCliSnippet }}</pre>
        <FluffmindButton
          variant="secondary"
          size="sm"
          class="mt-2"
          @click="copy(agentCliSnippet, t('settings.agent.cliSnippetCopied'), t('settings.agent.copyError'))"
        >
          {{ t('settings.agent.copySnippet') }}
        </FluffmindButton>

        <i18n-t keypath="settings.agent.skillHint" tag="p" class="mt-4 md3-body-md text-on-surface-variant">
          <template #path>
            <code class="text-primary">{{ code.skillPath }}</code>
          </template>
          <template #docs>
            <a
              href="https://chatondearu.github.io/fluffmind/guide/agents"
              target="_blank"
              rel="noopener"
              class="text-primary underline"
            >{{ t('settings.agent.docsLink') }}</a>
          </template>
        </i18n-t>
      </div>
    </section>

    <ul v-if="activeAgentTokens.length > 0" class="mt-6 divide-y divide-outline-variant">
      <li
        v-for="token in activeAgentTokens"
        :key="token.id"
        class="flex flex-wrap items-center justify-between gap-2 py-3"
      >
        <div>
          <p class="md3-title-sm">
            {{ token.name }}
          </p>
          <p class="md3-body-md text-on-surface-variant">
            {{ t('settings.agent.tokenMeta', { prefix: token.tokenPrefix, scope: token.scope, created: formatDate(token.createdAt) }) }}
          </p>
        </div>
        <FluffmindButton
          variant="danger"
          size="sm"
          :disabled="!canManage"
          @click="revokeTarget = token"
        >
          {{ t('settings.agent.revoke') }}
        </FluffmindButton>
      </li>
    </ul>
    <p v-else-if="agentEnabled" class="mt-4 md3-body-md text-on-surface-variant">
      {{ t('settings.agent.noActiveToken') }}
    </p>

    <p v-if="!canManage" class="mt-4 md3-body-md text-on-surface-variant">
      {{ t('settings.agent.ownersOnly') }}
    </p>
    <p v-if="agentSuccess" class="mt-4 md3-body-md text-tertiary">
      {{ agentSuccess }}
    </p>
    <p v-if="agentError" class="mt-4 md3-body-md text-error">
      {{ agentError }}
    </p>
    <FluffmindConfirmDialog
      v-model:open="revokeOpen"
      danger
      :title="t('settings.agent.revokeTitle')"
      :description="t('settings.agent.revokeConfirm', { name: revokeTarget?.name ?? '' })"
      :confirm-label="t('settings.agent.revoke')"
      :cancel-label="t('dialog.cancel')"
      :close-label="t('common.close')"
      @confirm="revokeTarget && revokeAgentToken(revokeTarget.id)"
    />
  </FluffmindCard>
</template>
