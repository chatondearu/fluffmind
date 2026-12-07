<script setup lang="ts">
import {
  FluffmindCard,
  FluffmindChip,
  FluffmindSelect,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

type SyncMode = 'git-live' | 'mesh-live'

const props = withDefaults(defineProps<{
  workspaceId: string
  canManage?: boolean
}>(), {
  canManage: true,
})

const { t } = useI18n()

// Identifiers shown in <code>: never translated.
const code = {
  authDisabledTrue: 'AUTH_DISABLED=true',
  syncModeEnv: 'SYNC_MODE',
}

const syncMode = ref<SyncMode>('git-live')
const loading = ref(false)
const saving = ref(false)
const error = ref<string | null>(null)
const success = ref<string | null>(null)

const syncModeOptions = computed(() => [
  { value: 'git-live' as const, label: t('settings.syncMode.optionGitLive') },
  { value: 'mesh-live' as const, label: t('settings.syncMode.optionMeshLive') },
])

async function loadSyncMode(): Promise<void> {
  if (!props.canManage)
    return

  loading.value = true
  error.value = null
  try {
    const response = await $fetch<{ syncMode: SyncMode }>('/api/workspaces/sync-mode', {
      query: { workspaceId: props.workspaceId },
    })
    syncMode.value = response.syncMode === 'mesh-live' ? 'mesh-live' : 'git-live'
  }
  catch (err) {
    const asRecord = err as { data?: { message?: string }, message?: string }
    error.value = asRecord.data?.message || asRecord.message || t('settings.syncMode.loadError')
  }
  finally {
    loading.value = false
  }
}

async function onSyncModeChange(next: SyncMode): Promise<void> {
  if (!props.canManage || next === syncMode.value)
    return

  saving.value = true
  error.value = null
  success.value = null
  const previous = syncMode.value
  syncMode.value = next

  try {
    const response = await $fetch<{ syncMode: SyncMode, previousSyncMode: SyncMode }>(
      '/api/workspaces/sync-mode',
      {
        method: 'PATCH',
        body: {
          workspaceId: props.workspaceId,
          syncMode: next,
        },
      },
    )
    syncMode.value = response.syncMode
    success.value = response.syncMode === 'mesh-live'
      ? t('settings.syncMode.meshLiveEnabled')
      : t('settings.syncMode.gitLiveRestored')
  }
  catch (err) {
    syncMode.value = previous
    const asRecord = err as { data?: { message?: string }, message?: string }
    error.value = asRecord.data?.message || asRecord.message || t('settings.syncMode.updateError')
  }
  finally {
    saving.value = false
  }
}

watch(() => props.workspaceId, () => {
  void loadSyncMode()
}, { immediate: true })
</script>

<template>
  <FluffmindCard padding="lg" class="mb-6">
    <div class="mb-4 flex flex-wrap items-center justify-between gap-2">
      <h2 class="md3-title-md">
        {{ t('settings.syncMode.title') }}
      </h2>
      <FluffmindChip variant="outlined">
        {{ syncMode === 'mesh-live' ? t('settings.syncMode.meshLive') : t('settings.syncMode.gitLive') }}
      </FluffmindChip>
    </div>

    <i18n-t keypath="settings.syncMode.intro" tag="p" class="mb-4 md3-body-md text-on-surface-variant">
      <template #or>
        <em>{{ t('settings.syncMode.or') }}</em>
      </template>
      <template #authDisabled>
        <code>{{ code.authDisabledTrue }}</code>
      </template>
      <template #syncModeEnv>
        <code>{{ code.syncModeEnv }}</code>
      </template>
    </i18n-t>

    <label v-if="canManage" class="block max-w-md">
      <span class="mb-2 block md3-label-lg">{{ t('settings.syncMode.modeLabel') }}</span>
      <FluffmindSelect
        :model-value="syncMode"
        :options="syncModeOptions"
        :disabled="loading || saving"
        @update:model-value="onSyncModeChange($event as SyncMode)"
      />
    </label>
    <p v-else class="md3-body-sm text-on-surface-variant">
      {{ t('settings.syncMode.ownerOnly') }}
    </p>

    <p v-if="error" class="mt-3 md3-body-sm text-error">
      {{ error }}
    </p>
    <p v-else-if="success" class="mt-3 md3-body-sm text-primary">
      {{ success }}
    </p>
  </FluffmindCard>
</template>
