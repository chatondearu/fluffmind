<script setup lang="ts">
import type { SegmentOption } from '../types.ts'

// Toggle buttons in a labelled group (`aria-pressed`), e.g. Rendered | Markdown.
interface Props {
  modelValue: string
  options: SegmentOption[]
  /** Accessible name of the group, e.g. "Editor mode". */
  label: string
}

defineProps<Props>()

const emit = defineEmits<{
  'update:modelValue': [value: string]
}>()
</script>

<template>
  <div
    role="group"
    :aria-label="label"
    class="inline-flex gap-0.5 rounded-md border border-hairline bg-surface-container p-0.5 font-sans"
  >
    <button
      v-for="option in options"
      :key="option.value"
      type="button"
      :aria-pressed="modelValue === option.value"
      class="inline-flex h-6.5 items-center gap-1 rounded-sm border-0 bg-transparent px-2.5 text-ui font-medium text-slate transition-colors aria-pressed:bg-canvas aria-pressed:text-ink aria-pressed:shadow-subtle"
      @click="emit('update:modelValue', option.value)"
    >
      <span v-if="option.icon" :class="option.icon" aria-hidden="true" />
      {{ option.label }}
    </button>
  </div>
</template>
