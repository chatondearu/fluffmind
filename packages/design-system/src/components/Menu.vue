<script setup lang="ts">
import { DropdownMenuContent, DropdownMenuPortal, DropdownMenuRoot, DropdownMenuTrigger } from 'reka-ui'
import { useId } from 'vue'

// Reka DropdownMenu: arrow keys, Esc / outside click close it and focus returns to the
// trigger, and it opens above the trigger when there is no room below. Layer 66: above the
// mobile drawer (65), whose tree rows have menus, below the palette (70).
interface Props {
  /** Accessible name of the menu, e.g. "Switch vault" (the trigger keeps its own name). */
  label: string
  align?: 'start' | 'center' | 'end'
}

withDefaults(defineProps<Props>(), {
  align: 'start',
})

const emit = defineEmits<{
  /** Prevent it to put the focus elsewhere than the trigger (an item that moved it). */
  closeAutoFocus: [event: Event]
}>()

const open = defineModel<boolean>('open', { default: false })
const labelId = useId()

// Opened by a click too, focus lands on the first item (Reka would focus the menu itself).
function focusFirstItem(event: Event) {
  const first = (event.target as HTMLElement | null)?.querySelector<HTMLElement>('[role="menuitem"]:not([data-disabled])')
  if (first) {
    event.preventDefault()
    first.focus()
  }
}
</script>

<template>
  <!-- Not modal: an outside click closes the menu and still reaches what it hits (prototype). -->
  <DropdownMenuRoot v-model:open="open" :modal="false">
    <DropdownMenuTrigger as-child>
      <slot name="trigger" />
    </DropdownMenuTrigger>
    <DropdownMenuPortal>
      <!-- aria-labelledby set here wins over Reka's default (the trigger's id). -->
      <DropdownMenuContent
        :aria-labelledby="labelId"
        :align="align"
        :side-offset="4"
        :collision-padding="8"
        class="z-66 max-h-80 min-w-55 overflow-auto p-1 md3-menu font-sans"
        @open-auto-focus="focusFirstItem"
        @close-auto-focus="emit('closeAutoFocus', $event)"
      >
        <span :id="labelId" class="sr-only">{{ label }}</span>
        <slot />
      </DropdownMenuContent>
    </DropdownMenuPortal>
  </DropdownMenuRoot>
</template>
