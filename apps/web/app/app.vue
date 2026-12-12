<script setup lang="ts">
import { FluffmindToaster } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
// Route changes are announced (the page title); a live region without role="status", which
// the toasts own (prototype #announcer).
const { message: announced } = useRouteAnnouncer()
</script>

<template>
  <div class="sr-only" aria-live="polite" aria-atomic="true">
    {{ announced }}
  </div>
  <NuxtLayout>
    <NuxtPage />
  </NuxtLayout>
  <FluffmindToaster :close-label="t('common.close')" :action-hint="action => t('common.toastActionHint', { action })" />
  <WindowCloseDialog />
</template>
