<script setup lang="ts">
import { $fetch } from 'ofetch'
import {
  FluffmindButton,
  FluffmindChip,
  FluffmindIconButton,
  FluffmindTooltip,
} from '@fluffmind/design-system/src/components'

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

const SNAPSHOT_LABELS: Record<SnapshotStatus['status'], string> = {
  off: '',
  unavailable: 'Snapshot unavailable',
  clean: 'Snapshot saved',
  pending: 'Snapshot pending',
  diverged: 'Diverged from remote',
  error: 'Snapshot failed',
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
  if (snapshot.value) return SNAPSHOT_LABELS[snapshot.value.status]
  const status = git.value
  if (!status) return ''
  if (status.behind > 0 && status.ahead > 0) {
    return `${status.behind} behind · ${status.ahead} ahead`
  }
  if (status.behind > 0) return `${status.behind} behind`
  if (status.ahead > 0) return `${status.ahead} ahead`
  return 'Up to date'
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
    actionError.value = errorMessage(error, 'Pull failed.')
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
    actionError.value = errorMessage(error, 'Snapshot failed.')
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
        {{ pending ? 'Checking sync…' : statusLabel }}
      </FluffmindChip>
      <FluffmindButton
        v-if="snapshot && snapshot.status !== 'unavailable'"
        variant="outlined"
        size="sm"
        :disabled="pulling || pending"
        @click="snapshotNow"
      >
        {{ pulling ? 'Snapshotting…' : 'Snapshot now' }}
      </FluffmindButton>
      <FluffmindButton
        v-else-if="(git?.behind ?? 0) > 0"
        variant="outlined"
        size="sm"
        :disabled="pulling || pending"
        @click="pullLatest"
      >
        {{ pulling ? 'Pulling…' : 'Pull' }}
      </FluffmindButton>
      <FluffmindTooltip v-else text="Refresh sync status">
        <FluffmindIconButton
          label="Refresh sync status"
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
