<script setup lang="ts">
import { DropdownMenuContent, DropdownMenuPortal, DropdownMenuRoot, DropdownMenuTrigger } from 'reka-ui'
import { useId } from 'vue'

// Reka DropdownMenu: arrow keys, Esc / outside click close it and focus returns to the
// trigger, and it opens above the trigger when there is no room below.
interface Props {
  /** Accessible name of the menu, e.g. "Switch vault" (the trigger keeps its own name). */
  label: string
  align?: 'start' | 'center' | 'end'
}

withDefaults(defineProps<Props>(), {
  align: 'start',
})

const open = defineModel<boolean>('open', { default: false })
const labelId = useId()
</script>

<template>
  <DropdownMenuRoot v-model:open="open">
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
        class="z-60 max-h-80 min-w-55 overflow-auto p-1 md3-menu font-sans"
      >
        <span :id="labelId" class="sr-only">{{ label }}</span>
        <slot />
      </DropdownMenuContent>
    </DropdownMenuPortal>
  </DropdownMenuRoot>
</template>
