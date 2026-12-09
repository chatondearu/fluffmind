<script setup lang="ts">
import { FluffmindConfirmDialog } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { answerClose, closeQuestion } from '../utils/window-close'

// The desktop window's close with edits not saved (ADR-027, utils/window-close.ts). Dismissed
// or unmounted without an answer: stay.
const { t } = useI18n()
const open = computed({
  get: () => closeQuestion.value,
  set: (value) => {
    if (!value) answerClose(false)
  },
})
onBeforeUnmount(() => answerClose(false))
</script>

<template>
  <FluffmindConfirmDialog
    v-model:open="open"
    danger
    :title="t('window.closeTitle')"
    :description="t('window.closeBody')"
    :confirm-label="t('window.closeAnyway')"
    :cancel-label="t('window.stay')"
    :close-label="t('common.close')"
    @confirm="answerClose(true)"
  />
</template>
