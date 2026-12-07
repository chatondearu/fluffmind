<script setup lang="ts">
import { $fetch } from 'ofetch'
import {
  FluffmindButton,
  FluffmindChip,
  FluffmindIconButton,
  FluffmindTooltip,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()

interface GitSyncStatus {
  remoteConfigured: boolean
  branch: string
  ahead: number
  behind: number
  diverged: boolean
}

/** Core-backed vaults (PLAN-043 R3): the Rust Git snapshot instead of git-live. */
interface SnapshotStatus {
  mode: 'off' | 'commit' | 'sync'
  status: 'off' | 'unavailable' | 'clean' | 'pending' | 'diverged' | 'error'
  message?: string
}

type SyncStatus = GitSyncStatus | { snapshot: SnapshotStatus }

// `off` shows no label. Literal t() calls so the i18n lint sees every key.
function snapshotLabel(status: SnapshotStatus['status']): string {
  return {
    off: '',
    unavailable: t('sync.snapshot.unavailable'),
    clean: t('sync.snapshot.clean'),
    pending: t('sync.snapshot.pending'),
    diverged: t('sync.snapshot.diverged'),
    error: t('sync.snapshot.error'),
  }[status]
}

const { data, refresh, pending } = await useFetch<SyncStatus>('/api/sync-status')

const pulling = ref(false)
const actionError = ref<string | null>(null)

const snapshot = computed(() => data.value && 'snapshot' in data.value ? data.value.snapshot : null)
const git = computed(() => data.value && !('snapshot' in data.value) ? data.value : null)

const visible = computed(() => snapshot.value
  ? snapshot.value.mode !== 'off'
  : git.value?.remoteConfigured === true)

const statusLabel = computed(() => {
  if (snapshot.value) {
    return snapshotLabel(snapshot.value.status)
  }
  const status = git.value
  if (!status) return ''
  if (status.behind > 0 && status.ahead > 0) {
    return `${t('sync.behind', { count: status.behind })} · ${t('sync.ahead', { count: status.ahead })}`
  }
  if (status.behind > 0) return t('sync.behind', { count: status.behind })
  if (status.ahead > 0) return t('sync.ahead', { count: status.ahead })
  return t('sync.upToDate')
})

const alarming = computed(() => snapshot.value
  ? snapshot.value.status === 'diverged' || snapshot.value.status === 'error'
  : (git.value?.behind ?? 0) > 0)

const statusVariant = computed<'filled' | 'outlined'>(() => {
  if (snapshot.value) return snapshot.value.status === 'pending' ? 'outlined' : 'filled'
  const status = git.value
  if (!status) return 'outlined'
  if (status.behind > 0) return 'filled'
  if (status.ahead > 0) return 'outlined'
  return 'filled'
})

function errorMessage(error: unknown, fallback: string): string {
  const asRecord = error as { data?: { message?: string }, statusMessage?: string, message?: string }
  return asRecord.data?.message ?? asRecord.statusMessage ?? asRecord.message ?? fallback
}

async function pullLatest() {
  pulling.value = true
  actionError.value = null
  try {
    // `body: {}` sends JSON: the Rust front door refuses other writes (CSRF guard).
    await $fetch('/api/sync/pull', { method: 'POST', body: {} })
    await refresh()
    await refreshNuxtData()
  } catch (error) {
    actionError.value = errorMessage(error, t('sync.pullFailed'))
  } finally {
    pulling.value = false
  }
}

async function snapshotNow() {
  pulling.value = true
  actionError.value = null
  try {
    const result = await $fetch<{ snapshot: SnapshotStatus }>('/api/sync/snapshot', { method: 'POST', body: {} })
    data.value = result
  } catch (error) {
    actionError.value = errorMessage(error, t('sync.snapshotFailed'))
  } finally {
    pulling.value = false
  }
}
</script>

<template>
  <div v-if="visible" class="flex flex-col items-end gap-1">
    <div class="flex items-center gap-2">
      <FluffmindChip
        :variant="statusVariant"
        size="sm"
        :class="alarming ? 'bg-error-container text-on-error-container' : ''"
      >
        {{ pending ? t('sync.checking') : statusLabel }}
      </FluffmindChip>
      <FluffmindButton
        v-if="snapshot && snapshot.status !== 'unavailable'"
        variant="secondary"
        size="sm"
        :disabled="pulling || pending"
        @click="snapshotNow"
      >
        {{ pulling ? t('sync.snapshotting') : t('sync.snapshotNow') }}
      </FluffmindButton>
      <FluffmindButton
        v-else-if="(git?.behind ?? 0) > 0"
        variant="secondary"
        size="sm"
        :disabled="pulling || pending"
        @click="pullLatest"
      >
        {{ pulling ? t('sync.pulling') : t('sync.pull') }}
      </FluffmindButton>
      <FluffmindTooltip v-else :text="t('sync.refresh')">
        <FluffmindIconButton
          :label="t('sync.refresh')"
          size="sm"
          :disabled="pending"
          @click="refresh()"
        >
          ↻
        </FluffmindIconButton>
      </FluffmindTooltip>
    </div>
    <p v-if="snapshot?.message && alarming" class="max-w-xs text-right md3-label-md text-error">
      {{ snapshot.message }}
    </p>
    <p v-if="actionError" class="max-w-xs text-right md3-label-md text-error">
      {{ actionError }}
    </p>
  </div>
</template>
