<script setup lang="ts">
import { FluffmindIconButton } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

// Pane header: breadcrumb `vault / folders / page`, the Read-only badge, and the close
// button of the right pane.
defineProps<{
  folders: string[]
  current: string
  readOnly?: boolean
  closable?: boolean
}>()
const emit = defineEmits<{ close: [] }>()

const { t } = useI18n()
const { current: vault } = useVaults()
</script>

<template>
  <div class="pane-head">
    <div class="crumbs" data-testid="breadcrumb">
      <NuxtLink :to="`/v/${encodeURIComponent(vault.id)}`">{{ vault.name }}</NuxtLink>
      <template v-for="(folder, i) in folders" :key="i">
        <span aria-hidden="true">/</span><span>{{ folder }}</span>
      </template>
      <span aria-hidden="true">/</span><span aria-current="page" class="crumb-current">{{ current }}</span>
    </div>
    <span v-if="readOnly" class="badge">{{ t('shell.readOnly') }}</span>
    <FluffmindIconButton v-if="closable" class="ml-auto" :label="t('shell.closeRight')" @click="emit('close')">
      <span class="i-lucide-x" aria-hidden="true" />
    </FluffmindIconButton>
  </div>
</template>
