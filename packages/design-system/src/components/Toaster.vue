<script setup lang="ts">
import { computed } from 'vue'

import { useToast } from '../toast'
import Button from './Button.vue'
import IconButton from './IconButton.vue'

// Mounted once (app root). The two live regions exist before any toast, so screen
// readers announce what lands in them: `status` for info, `alert` for errors. Their explicit
// `aria-live` keeps them out of what a modal dialog hides (aria-hidden spares live regions), so
// a copy button inside a dialog is still heard.
interface Props {
  /** Accessible name of an error toast's close button (errors do not auto-dismiss). */
  closeLabel: string
}

defineProps<Props>()

const { toasts, dismiss, act } = useToast()
const info = computed(() => toasts.value.filter(t => t.tone === 'info'))
const errors = computed(() => toasts.value.filter(t => t.tone === 'error'))
</script>

<template>
  <!-- Below 768px the app's bottom bar holds the primary controls: toasts sit above it, and
       above the iOS on-screen keyboard (`--keyboard-inset`, set by the app shell). -->
  <div class="pointer-events-none fixed bottom-4 left-1/2 z-70 grid w-max max-w-[calc(100vw-var(--fm-space-xxl))] -translate-x-1/2 font-sans lt-md:bottom-[calc(var(--fm-top-bar-height)+var(--fm-space-xl)+env(safe-area-inset-bottom)+var(--keyboard-inset,0rem))]">
    <div role="alert" aria-live="assertive" class="grid gap-2" :class="{ 'mb-2': errors.length && info.length }">
      <div
        v-for="toast in errors"
        :key="toast.id"
        class="pointer-events-auto flex items-center gap-2 rounded-md border border-hairline bg-canvas py-1.5 pl-3.5 pr-1.5 text-ui text-error shadow-card"
      >
        <span class="min-w-0 flex-1">{{ toast.message }}</span>
        <IconButton :label="closeLabel" size="sm" @click="dismiss(toast.id)">
          <span class="i-lucide-x" aria-hidden="true" />
        </IconButton>
      </div>
    </div>
    <div role="status" aria-live="polite" class="grid gap-2">
      <div
        v-for="toast in info"
        :key="toast.id"
        class="pointer-events-auto flex items-center gap-2 rounded-md border border-hairline bg-canvas pl-3.5 text-ui text-charcoal shadow-card"
        :class="toast.action ? 'py-1.5 pr-1.5' : 'py-2.5 pr-3.5'"
      >
        <span class="min-w-0 flex-1">{{ toast.message }}</span>
        <Button v-if="toast.action" variant="ghost" size="sm" @click="act(toast.id)">
          {{ toast.action.label }}
        </Button>
      </div>
    </div>
  </div>
</template>
