<script setup lang="ts">
import { FluffmindButton, FluffmindConfirmDialog, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import type { BranchWriter, GithubStatus } from '../../composables/useGithubStatus'
import { claimWriter } from '../../composables/useGithubStatus'

// "Claim writer" (ADR-034 § 5): the GitHub banner's button and Settings → Vault's. The confirm
// names the instance that writes the branch now, when another one does.
const props = defineProps<{ vault: string, writer: BranchWriter | null, label: string, size?: 'sm' | 'md', variant?: 'primary' | 'secondary' }>()
const emit = defineEmits<{ changed: [status: GithubStatus] }>()
const { t } = useI18n()
const toast = useToast()
const open = ref(false)
const busy = ref(false)

const description = computed(() => props.writer
  ? t('settings.vault.github.claimTakeOver', { name: props.writer.label || t('settings.vault.github.anotherInstance') })
  : t('settings.vault.github.claimDescription'))

async function claim() {
  if (busy.value) return
  busy.value = true
  try {
    const status = await claimWriter(props.vault)
    emit('changed', status)
    const s = status.snapshot
    if (s?.writer?.ours) toast.show(t('settings.vault.github.claimed'))
    else toast.show(s?.message ?? t('settings.saveFailed'), 'error')
  }
  catch (error) {
    toast.show((error as { data?: { error?: string } }).data?.error ?? t('settings.saveFailed'), 'error')
  }
  finally {
    busy.value = false
  }
}
</script>

<template>
  <FluffmindButton :size="size" :variant="variant" :disabled="busy" @click="open = true">
    {{ label }}
  </FluffmindButton>
  <FluffmindConfirmDialog
    v-model:open="open"
    :title="t('settings.vault.github.claimConfirm')"
    :description="description"
    :confirm-label="t('settings.vault.github.claimAction')"
    :cancel-label="t('dialog.cancel')"
    :close-label="t('common.close')"
    @confirm="claim"
  />
</template>
