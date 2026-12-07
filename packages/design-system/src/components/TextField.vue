<script setup lang="ts">
import Field from './Field.vue'

defineOptions({ inheritAttrs: false })

interface Props {
  modelValue?: string
  type?: string
  placeholder?: string
  disabled?: boolean
  readonly?: boolean
  id?: string
  label?: string
  help?: string
  error?: string
}

withDefaults(defineProps<Props>(), {
  modelValue: '',
  type: 'text',
  placeholder: '',
  disabled: false,
  readonly: false,
})

const emit = defineEmits<{
  'update:modelValue': [value: string]
}>()

function onInput(event: Event) {
  emit('update:modelValue', (event.target as HTMLInputElement).value)
}
</script>

<template>
  <Field v-slot="field" :id="id" :label="label" :help="help" :error="error">
    <input
      :id="field.id"
      :type="type"
      :value="modelValue"
      :placeholder="placeholder"
      :disabled="disabled"
      :readonly="readonly"
      :aria-describedby="field.describedby"
      :aria-invalid="field.invalid || undefined"
      v-bind="$attrs"
      class="md3-field h-10 disabled:cursor-not-allowed disabled:opacity-60 aria-invalid:border-error"
      @input="onInput"
    >
  </Field>
</template>
