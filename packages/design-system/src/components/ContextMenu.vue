<script setup lang="ts">
import { ContextMenuContent, ContextMenuPortal, ContextMenuRoot, ContextMenuTrigger } from 'reka-ui'
import { useId } from 'vue'

// Reka ContextMenu: a right-click, or a long press on touch (`press-delay`), opens the same
// `MenuItem` / `MenuSeparator` rows as `Menu` at the pointer. Esc or an outside click closes
// it; `close-auto-focus` lets the caller put the focus back on its row.
interface Props {
  /** Accessible name of the menu, e.g. "Actions for Roadmap". */
  label: string
  /** No menu (a row with nothing to offer): the browser's own right-click stays. */
  disabled?: boolean
  /** Touch: how long a press waits before opening, in ms. */
  pressDelay?: number
}

withDefaults(defineProps<Props>(), {
  disabled: false,
  pressDelay: 500,
})

const emit = defineEmits<{
  closeAutoFocus: [event: Event]
}>()

const open = defineModel<boolean>('open', { default: false })
const labelId = useId()

function focusFirstItem(event: Event) {
  const first = (event.target as HTMLElement | null)?.querySelector<HTMLElement>('[role="menuitem"]:not([data-disabled])')
  if (first) {
    event.preventDefault()
    first.focus()
  }
}
</script>

<template>
  <ContextMenuRoot v-model:open="open" :modal="false" :press-open-delay="pressDelay">
    <ContextMenuTrigger as-child :disabled="disabled">
      <slot name="trigger" />
    </ContextMenuTrigger>
    <ContextMenuPortal>
      <ContextMenuContent
        :aria-labelledby="labelId"
        :collision-padding="8"
        class="z-60 max-h-80 min-w-55 overflow-auto p-1 md3-menu font-sans"
        @open-auto-focus="focusFirstItem"
        @close-auto-focus="emit('closeAutoFocus', $event)"
      >
        <span :id="labelId" class="sr-only">{{ label }}</span>
        <slot />
      </ContextMenuContent>
    </ContextMenuPortal>
  </ContextMenuRoot>
</template>
