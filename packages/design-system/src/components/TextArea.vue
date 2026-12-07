<script setup lang="ts">
import Field from './Field.vue'

defineOptions({ inheritAttrs: false })

interface Props {
  modelValue?: string
  placeholder?: string
  disabled?: boolean
  readonly?: boolean
  id?: string
  rows?: number
  label?: string
  help?: string
  error?: string
}

withDefaults(defineProps<Props>(), {
  modelValue: '',
  placeholder: '',
  disabled: false,
  readonly: false,
  rows: 3,
})

const emit = defineEmits<{
  'update:modelValue': [value: string]
}>()

function onInput(event: Event) {
  emit('update:modelValue', (event.target as HTMLTextAreaElement).value)
}
</script>

<template>
  <Field v-slot="field" :id="id" :label="label" :help="help" :error="error">
    <textarea
      :id="field.id"
      :value="modelValue"
      :placeholder="placeholder"
      :disabled="disabled"
      :readonly="readonly"
      :rows="rows"
      :aria-describedby="field.describedby"
      :aria-invalid="field.invalid || undefined"
      v-bind="$attrs"
      class="md3-field min-h-20 resize-y disabled:cursor-not-allowed disabled:opacity-60 aria-invalid:border-error"
      @input="onInput"
    />
  </Field>
</template>
