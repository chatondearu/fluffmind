<script setup lang="ts">
import { Primitive } from 'reka-ui'

export type ButtonVariant = 'primary' | 'secondary' | 'ghost' | 'danger' | 'danger-fill'

interface Props {
  /** `danger-fill` is for the confirm button of a destructive dialog only (DESIGN.md). */
  variant?: ButtonVariant
  size?: 'sm' | 'md' | 'lg'
  disabled?: boolean
  type?: 'button' | 'submit' | 'reset'
  /** Style the single child (a link) as the button instead of nesting a button in it. */
  asChild?: boolean
}

withDefaults(defineProps<Props>(), {
  variant: 'primary',
  size: 'md',
  disabled: false,
  type: 'button',
  asChild: false,
})

const sizeClass: Record<'sm' | 'md' | 'lg', string> = {
  sm: 'h-7 px-2 text-caption',
  md: 'h-8 px-3 text-ui',
  lg: 'h-10 px-4.5 text-ui',
}

const variantClass: Record<ButtonVariant, string> = {
  'primary': 'bg-primary text-on-primary hover:bg-primary-pressed disabled:bg-surface-high disabled:text-slate',
  'secondary': 'border-border-input text-charcoal hover:bg-surface-container',
  'ghost': 'rounded-sm text-charcoal hover:bg-surface-container',
  'danger': 'border-border-input text-error hover:bg-surface-container',
  'danger-fill': 'bg-error text-canvas hover:bg-error/90',
}
</script>

<template>
  <Primitive
    as="button"
    :as-child="asChild"
    :type="asChild ? undefined : type"
    :disabled="asChild ? undefined : disabled"
    class="inline-flex items-center justify-center gap-1.5 whitespace-nowrap rounded-md border border-solid border-transparent font-medium font-sans no-underline transition-colors disabled:cursor-not-allowed disabled:opacity-60"
    :class="[sizeClass[size], variantClass[variant]]"
  >
    <slot />
  </Primitive>
</template>
