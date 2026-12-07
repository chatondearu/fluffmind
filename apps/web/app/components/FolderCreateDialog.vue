<script setup lang="ts">
import {
  FluffmindButton,
  FluffmindDialog,
  FluffmindTextField,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
const open = defineModel<boolean>('open', { default: false })

defineProps<{
  title?: string
  description?: string
}>()

const emit = defineEmits<{
  confirm: [name: string]
}>()

const name = ref('')

watch(open, (value) => {
  if (value) name.value = ''
})

function submit() {
  const trimmed = name.value.trim()
  if (!trimmed) return
  emit('confirm', trimmed)
  open.value = false
}
</script>

<template>
  <FluffmindDialog
    :open="open"
    :title="title ?? t('dialog.newFolder')"
    :description="description ?? t('dialog.newFolderDescription')"
    :close-label="t('common.close')"
    @update:open="open = $event"
  >
    <form class="flex flex-col gap-4" @submit.prevent="submit">
      <FluffmindTextField
        v-model="name"
        :placeholder="t('dialog.folderName')"
      />
      <div class="flex justify-end gap-2">
        <FluffmindButton variant="text" type="button" @click="open = false">
          {{ t('dialog.cancel') }}
        </FluffmindButton>
        <FluffmindButton type="submit" :disabled="!name.trim()">
          {{ t('dialog.create') }}
        </FluffmindButton>
      </div>
    </form>
  </FluffmindDialog>
</template>
