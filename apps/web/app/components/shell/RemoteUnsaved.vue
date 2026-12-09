<script setup lang="ts">
import { FluffmindButton } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import type { RemoteFailure } from '../../utils/remotes'

// A note or board edit the binary could not save on its remote server (RS6, PRD-045 R3a): the
// text stays in the editor and saves once the server is back (useRemoteRetry). Sign in again
// opens Settings → Servers in another tab, so leaving never drops the edit; Try again saves now.
defineProps<{ failure: RemoteFailure }>()
const emit = defineEmits<{ retry: [] }>()

const { t } = useI18n()
</script>

<template>
  <div class="remote-unsaved" role="alert" data-testid="remote-unsaved">
    <p>
      <strong>{{ t(`remotes.unsaved.${failure.reason}.title`, { name: failure.server.name }) }}</strong>
      {{ t(`remotes.unsaved.${failure.reason}.body`, { name: failure.server.name }) }}
    </p>
    <div class="remote-unsaved-actions">
      <FluffmindButton v-if="failure.reason === 'signed-out'" as-child>
        <a :href="`/settings/servers?signIn=${encodeURIComponent(failure.server.id)}`" target="_blank" rel="noopener">{{ t('remotes.signInAgain') }}</a>
      </FluffmindButton>
      <FluffmindButton :variant="failure.reason === 'signed-out' ? 'secondary' : 'primary'" @click="emit('retry')">
        {{ t('shell.loadFailed.retry') }}
      </FluffmindButton>
    </div>
  </div>
</template>
