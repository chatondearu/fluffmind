<script setup lang="ts">
import { computed, useId } from 'vue'

import type { SelectOption } from '../types.ts'

// Native radios (arrow keys, form semantics) in a labelled `radiogroup` (DESIGN.md § Forms).
interface Props {
  modelValue?: string
  options: SelectOption[]
  label: string
  help?: string
  error?: string
  /** Stacked rows instead of the wrapping inline row. */
  vertical?: boolean
  disabled?: boolean
  /** The label names the group for screen readers only (a heading above already says it). */
  labelHidden?: boolean
}

const props = withDefaults(defineProps<Props>(), {
  modelValue: '',
  vertical: false,
  disabled: false,
  labelHidden: false,
})

const emit = defineEmits<{
  'update:modelValue': [value: string]
}>()

const id = useId()
const describedby = computed(() => [
  props.error ? `${id}-error` : '',
  props.help ? `${id}-help` : '',
].filter(Boolean).join(' ') || undefined)
</script>

<template>
  <div
    role="radiogroup"
    :aria-labelledby="`${id}-label`"
    :aria-describedby="describedby"
    :aria-invalid="!!error || undefined"
    class="grid gap-1 font-sans"
  >
    <span :id="`${id}-label`" class="text-ui font-medium text-ink" :class="{ 'sr-only': labelHidden }">{{ label }}</span>
    <div class="flex" :class="vertical ? 'flex-col gap-1' : 'flex-wrap gap-x-5 gap-y-2'">
      <label
        v-for="option in options"
        :key="option.value"
        class="inline-flex min-h-8 cursor-pointer items-center gap-1.5 text-ui text-charcoal"
        :class="{ 'cursor-not-allowed opacity-60': disabled || option.disabled }"
        :lang="option.lang"
      >
        <input
          type="radio"
          class="m-0 h-4 w-4 accent-primary"
          :name="id"
          :value="option.value"
          :checked="modelValue === option.value"
          :disabled="disabled || option.disabled"
          @change="emit('update:modelValue', option.value)"
        >
        {{ option.label }}
      </label>
    </div>
    <p v-if="error" :id="`${id}-error`" class="m-0 text-caption text-error">
      {{ error }}
    </p>
    <p v-if="help" :id="`${id}-help`" class="m-0 text-caption text-slate">
      {{ help }}
    </p>
  </div>
</template>
