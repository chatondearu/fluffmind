<script setup lang="ts">
import Tooltip from './Tooltip.vue'

// Attributes (class, listeners, a menu trigger's props) belong on the button, not the tooltip.
defineOptions({ inheritAttrs: false })

interface Props {
  /** Accessible name, also shown as the tooltip: an icon alone never names a button. */
  label: string
  size?: 'sm' | 'md' | 'lg'
  disabled?: boolean
  type?: 'button' | 'submit' | 'reset'
}

withDefaults(defineProps<Props>(), {
  size: 'md',
  disabled: false,
  type: 'button',
})

const sizeClass: Record<'sm' | 'md' | 'lg', string> = {
  sm: 'h-6 w-6 text-caption',
  md: 'h-7 w-7 text-ui',
  lg: 'h-10 w-10 text-body',
}
</script>

<template>
  <Tooltip :text="label">
    <button
      :type="type"
      :disabled="disabled"
      :aria-label="label"
      v-bind="$attrs"
      class="inline-flex shrink-0 items-center justify-center rounded-sm text-slate transition-colors hover:bg-surface-high hover:text-ink aria-expanded:bg-surface-high aria-expanded:text-ink aria-pressed:bg-surface-high aria-pressed:text-ink disabled:cursor-not-allowed disabled:opacity-60"
      :class="sizeClass[size]"
    >
      <slot />
    </button>
  </Tooltip>
</template>
