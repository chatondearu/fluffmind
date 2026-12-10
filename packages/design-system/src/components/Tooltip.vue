<script setup lang="ts">
import { TooltipContent, TooltipPortal, TooltipProvider, TooltipRoot, TooltipTrigger } from 'reka-ui'

interface Props {
  text: string
  disabled?: boolean
}

defineProps<Props>()
</script>

<template>
  <TooltipProvider :delay-duration="400">
    <TooltipRoot :disabled="disabled">
      <TooltipTrigger as-child>
        <slot />
      </TooltipTrigger>
      <TooltipPortal>
        <TooltipContent class="z-80 rounded-sm bg-ink px-2 py-1 text-micro text-canvas font-sans shadow-card" :side-offset="6">
          {{ text }}
        </TooltipContent>
      </TooltipPortal>
    </TooltipRoot>
  </TooltipProvider>
</template>
