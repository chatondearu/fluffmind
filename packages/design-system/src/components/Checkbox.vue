<script setup lang="ts">
import { CheckboxIndicator, CheckboxRoot } from 'reka-ui'
import { computed, useId } from 'vue'

interface Props {
  modelValue?: boolean
  disabled?: boolean
  id?: string
  label?: string
  help?: string
  error?: string
  /** Ids of other elements that describe the box (e.g. why it is disabled). */
  describedby?: string
}

const props = withDefaults(defineProps<Props>(), {
  modelValue: false,
  disabled: false,
})

const emit = defineEmits<{
  'update:modelValue': [value: boolean]
}>()

const autoId = useId()
const id = computed(() => props.id ?? autoId)
const describedby = computed(() => [
  props.error ? `${id.value}-error` : '',
  props.help ? `${id.value}-help` : '',
  props.describedby ?? '',
].filter(Boolean).join(' ') || undefined)
</script>

<template>
  <div class="inline-grid gap-1">
    <label class="inline-flex min-h-8 cursor-pointer items-center gap-2 text-ui text-charcoal font-sans">
      <CheckboxRoot
        :id="id"
        :model-value="modelValue"
        :disabled="disabled"
        :aria-describedby="describedby"
        :aria-invalid="!!error || undefined"
        class="flex h-4 w-4 shrink-0 items-center justify-center rounded-xs border border-border-input bg-canvas transition-colors data-[state=checked]:border-primary data-[state=checked]:bg-primary disabled:cursor-not-allowed disabled:opacity-60"
        @update:model-value="emit('update:modelValue', $event === true)"
      >
        <CheckboxIndicator class="flex text-micro text-on-primary">
          <span class="i-lucide-check" aria-hidden="true" />
        </CheckboxIndicator>
      </CheckboxRoot>
      <span v-if="$slots.default || label" class="min-w-0 flex-1">
        <slot>{{ label }}</slot>
      </span>
    </label>
    <p v-if="error" :id="`${id}-error`" class="m-0 text-caption text-error font-sans">
      {{ error }}
    </p>
    <p v-if="help" :id="`${id}-help`" class="m-0 text-caption text-slate font-sans">
      {{ help }}
    </p>
  </div>
</template>
