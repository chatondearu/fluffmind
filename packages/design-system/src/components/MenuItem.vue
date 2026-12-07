<script setup lang="ts">
import { DropdownMenuItem } from 'reka-ui'

interface Props {
  /** UnoCSS icon class shown before the label, e.g. `i-lucide-pencil`. */
  icon?: string
  /** Shown after the label in `slate`, e.g. "read-only". */
  hint?: string
  danger?: boolean
  disabled?: boolean
}

defineProps<Props>()

const emit = defineEmits<{
  select: [event: Event]
}>()
</script>

<template>
  <DropdownMenuItem
    :disabled="disabled"
    class="flex min-h-8 w-full cursor-pointer items-center gap-2 rounded-sm px-2 py-1 text-ui outline-none data-[disabled]:cursor-not-allowed data-[highlighted]:bg-surface-high data-[disabled]:opacity-60"
    :class="danger ? 'text-error' : 'text-charcoal'"
    @select="emit('select', $event)"
  >
    <span v-if="icon" :class="icon" class="text-slate" aria-hidden="true" />
    <span class="min-w-0 flex-1 truncate"><slot /></span>
    <span v-if="hint" class="text-micro text-slate">{{ hint }}</span>
    <slot name="end" />
  </DropdownMenuItem>
</template>
