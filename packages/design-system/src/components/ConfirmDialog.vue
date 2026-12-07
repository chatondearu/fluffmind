<script setup lang="ts">
import { computed, ref, watch } from 'vue'

import Button from './Button.vue'
import Dialog from './Dialog.vue'
import TextField from './TextField.vue'

// "Are you sure?" on top of Dialog. `danger` fills the confirm button with `error`
// (DESIGN.md: the only place a filled danger button appears). With `confirmValue`, the
// confirm button stays disabled until that exact text is typed (type-to-confirm).
interface Props {
  title: string
  description?: string
  confirmLabel: string
  cancelLabel: string
  closeLabel: string
  danger?: boolean
  confirmValue?: string
  /** Label of the type-to-confirm field, e.g. "Type the vault name to confirm"; the title when omitted. */
  confirmValueLabel?: string
}

const props = withDefaults(defineProps<Props>(), {
  description: '',
  danger: false,
})

const open = defineModel<boolean>('open', { default: false })

const emit = defineEmits<{
  confirm: []
}>()

const typed = ref('')
const canConfirm = computed(() => !props.confirmValue || typed.value.trim() === props.confirmValue)

watch(open, (isOpen) => {
  if (isOpen)
    typed.value = ''
})

function confirm() {
  if (!canConfirm.value)
    return
  emit('confirm')
  open.value = false
}
</script>

<template>
  <Dialog
    v-model:open="open"
    :title="title"
    :description="description"
    :close-label="closeLabel"
    @submit="confirm"
  >
    <TextField
      v-if="confirmValue"
      v-model="typed"
      :label="confirmValueLabel || title"
      :placeholder="confirmValue"
      autocomplete="off"
    />
    <template #actions>
      <Button variant="secondary" @click="open = false">
        {{ cancelLabel }}
      </Button>
      <Button type="submit" :variant="danger ? 'danger-fill' : 'primary'" :disabled="!canConfirm">
        {{ confirmLabel }}
      </Button>
    </template>
  </Dialog>
</template>
