<script setup lang="ts">
import { $fetch } from 'ofetch'
import {
  FluffmindButton,
  FluffmindChip,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()

/** The vault's Git snapshot (PLAN-043 R3). */
interface SnapshotStatus {
  mode: 'off' | 'commit' | 'sync'
  status: 'off' | 'unavailable' | 'clean' | 'pending' | 'diverged' | 'error'
  message?: string
}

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

const { data, pending } = await useFetch<{ snapshot: SnapshotStatus }>('/api/sync-status')

const running = ref(false)
const actionError = ref<string | null>(null)

const snapshot = computed(() => data.value?.snapshot ?? null)
const visible = computed(() => !!snapshot.value && snapshot.value.mode !== 'off')
const alarming = computed(() => snapshot.value?.status === 'diverged' || snapshot.value?.status === 'error')

function errorMessage(error: unknown, fallback: string): string {
  const asRecord = error as { data?: { message?: string }, statusMessage?: string, message?: string }
  return asRecord.data?.message ?? asRecord.statusMessage ?? asRecord.message ?? fallback
}

async function snapshotNow() {
  running.value = true
  actionError.value = null
  try {
    // `body: {}` sends JSON: the core refuses other writes (CSRF guard).
    data.value = await $fetch<{ snapshot: SnapshotStatus }>('/api/sync/snapshot', { method: 'POST', body: {} })
  } catch (error) {
    actionError.value = errorMessage(error, t('sync.snapshotFailed'))
  } finally {
    running.value = false
  }
}
</script>

<template>
  <div v-if="visible && snapshot" class="flex flex-col items-end gap-1">
    <div class="flex items-center gap-2">
      <FluffmindChip
        :variant="snapshot.status === 'pending' ? 'outlined' : 'filled'"
        size="sm"
        :class="alarming ? 'bg-error-container text-on-error-container' : ''"
      >
        {{ pending ? t('sync.checking') : snapshotLabel(snapshot.status) }}
      </FluffmindChip>
      <FluffmindButton
        v-if="snapshot.status !== 'unavailable'"
        variant="secondary"
        size="sm"
        :disabled="running || pending"
        @click="snapshotNow"
      >
        {{ running ? t('sync.snapshotting') : t('sync.snapshotNow') }}
      </FluffmindButton>
    </div>
    <p v-if="snapshot.message && alarming" class="max-w-xs text-right md3-label-md text-error">
      {{ snapshot.message }}
    </p>
    <p v-if="actionError" class="max-w-xs text-right md3-label-md text-error">
      {{ actionError }}
    </p>
  </div>
</template>
