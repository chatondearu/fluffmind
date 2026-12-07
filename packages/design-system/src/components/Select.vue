<script lang="ts">
export type { SelectOption } from '../types.ts'
</script>

<script setup lang="ts">
import {
  SelectContent,
  SelectItem,
  SelectItemIndicator,
  SelectItemText,
  SelectPortal,
  SelectRoot,
  SelectTrigger,
  SelectValue,
  SelectViewport,
} from 'reka-ui'

import type { SelectOption } from '../types.ts'
import Field from './Field.vue'

defineOptions({ inheritAttrs: false })

interface Props {
  modelValue?: string
  options: SelectOption[]
  placeholder?: string
  disabled?: boolean
  id?: string
  label?: string
  help?: string
  error?: string
}

withDefaults(defineProps<Props>(), {
  modelValue: '',
  placeholder: '',
  disabled: false,
})

const emit = defineEmits<{
  'update:modelValue': [value: string]
}>()
</script>

<template>
  <Field v-slot="field" :id="id" :label="label" :help="help" :error="error">
    <SelectRoot
      :model-value="modelValue"
      :disabled="disabled"
      @update:model-value="emit('update:modelValue', String($event ?? ''))"
    >
      <SelectTrigger
        :id="field.id"
        :aria-describedby="field.describedby"
        :aria-invalid="field.invalid || undefined"
        v-bind="$attrs"
        class="md3-field inline-flex h-10 items-center justify-between gap-2 text-left aria-invalid:border-error data-[placeholder]:text-placeholder disabled:cursor-not-allowed disabled:opacity-60"
      >
        <SelectValue :placeholder="placeholder" />
        <span aria-hidden="true" class="i-lucide-chevron-down text-slate" />
      </SelectTrigger>
      <SelectPortal>
        <SelectContent
          position="popper"
          class="z-60 max-h-80 min-w-[var(--reka-select-trigger-width)] overflow-hidden md3-menu"
          :side-offset="4"
        >
          <SelectViewport class="p-1">
            <SelectItem
              v-for="option in options"
              :key="option.value"
              :value="option.value"
              class="flex min-h-8 cursor-pointer items-center gap-2 rounded-sm px-2 text-ui text-charcoal font-sans outline-none data-[highlighted]:bg-surface-high"
            >
              <SelectItemText>{{ option.label }}</SelectItemText>
              <SelectItemIndicator class="ml-auto flex text-primary">
                <span aria-hidden="true" class="i-lucide-check" />
              </SelectItemIndicator>
            </SelectItem>
          </SelectViewport>
        </SelectContent>
      </SelectPortal>
    </SelectRoot>
  </Field>
</template>
