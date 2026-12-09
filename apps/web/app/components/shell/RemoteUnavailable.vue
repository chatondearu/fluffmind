<script setup lang="ts">
import { FluffmindButton } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import type { RemoteFailure } from '../../utils/remotes'

// A remote vault the local binary could not reach (RS5, PRD-045 R3a): what happened and what
// to do, never a blank page or the local lock page. Retry probes the servers again
// (`GET /api/remotes`) and reloads the vault list first.
const props = defineProps<{ failure: RemoteFailure }>()
const emit = defineEmits<{ retry: [] }>()

const { t } = useI18n()
const name = computed(() => props.failure.server.name)
const retrying = ref(false)

async function retry() {
  retrying.value = true
  try {
    await $fetch('/api/remotes').catch(() => {})
    await loadVaults()
    emit('retry')
  }
  finally {
    retrying.value = false
  }
}
</script>

<template>
  <div class="empty" data-testid="remote-unavailable">
    <span class="icon" :class="failure.reason === 'signed-out' ? 'i-lucide-log-in' : 'i-lucide-cloud-off'" aria-hidden="true" />
    <h2>{{ t(`remotes.unavailable.${failure.reason}.title`, { name }) }}</h2>
    <p>{{ t(`remotes.unavailable.${failure.reason}.body`, { name }) }}</p>
    <div class="empty-actions">
      <FluffmindButton v-if="failure.reason === 'signed-out'" size="lg" @click="navigateTo(`/settings/servers?signIn=${encodeURIComponent(failure.server.id)}`)">
        {{ t('remotes.signInAgain') }}
      </FluffmindButton>
      <FluffmindButton size="lg" :variant="failure.reason === 'signed-out' ? 'secondary' : 'primary'" :disabled="retrying" @click="retry">
        {{ t('shell.loadFailed.retry') }}
      </FluffmindButton>
    </div>
  </div>
</template>
