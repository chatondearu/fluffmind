<script setup lang="ts">
import {
  FluffmindButton,
  FluffmindDialog,
  FluffmindTextField,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
const open = defineModel<boolean>('open', { default: false })

const props = defineProps<{
  title?: string
  description?: string
  initialValue?: string
  placeholder?: string
  confirmLabel?: string
}>()

const emit = defineEmits<{
  confirm: [value: string]
}>()

const value = ref('')

watch(open, (isOpen) => {
  if (isOpen) {
    value.value = props.initialValue ?? ''
  }
})

function submit() {
  const trimmed = value.value.trim()
  if (!trimmed) return
  emit('confirm', trimmed)
  open.value = false
}
</script>

<template>
  <FluffmindDialog
    :open="open"
    :title="title ?? t('dialog.rename')"
    :description="description"
    :close-label="t('common.close')"
    @update:open="open = $event"
  >
    <form class="flex flex-col gap-4" @submit.prevent="submit">
      <FluffmindTextField
        v-model="value"
        :placeholder="placeholder ?? t('dialog.newName')"
      />
      <div class="flex justify-end gap-2">
        <FluffmindButton variant="text" type="button" @click="open = false">
          {{ t('dialog.cancel') }}
        </FluffmindButton>
        <FluffmindButton type="submit" :disabled="!value.trim()">
          {{ confirmLabel ?? t('dialog.ok') }}
        </FluffmindButton>
      </div>
    </form>
  </FluffmindDialog>
</template>
