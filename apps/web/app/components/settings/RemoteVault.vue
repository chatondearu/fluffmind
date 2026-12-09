<script setup lang="ts">
import { FluffmindButton } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import type { RemoteServer } from '../../utils/remotes'

// A remote server's vault (RS5, PRD-045 § 4): its settings, access, agents, GitHub and
// snapshots are managed on that server's own web app, never from here.
defineProps<{ server: RemoteServer }>()

const { t } = useI18n()
</script>

<template>
  <div>
    <p class="help settings-notice" data-testid="remote-vault">
      {{ t('settings.servers.remoteVault', { name: server.name }) }}
    </p>
    <FluffmindButton v-if="server.origin" variant="secondary" as-child>
      <a :href="server.origin" target="_blank" rel="noopener noreferrer">
        {{ t('settings.servers.manageOn', { name: server.name }) }}
        <span class="i-lucide-external-link" aria-hidden="true" />
      </a>
    </FluffmindButton>
  </div>
</template>
