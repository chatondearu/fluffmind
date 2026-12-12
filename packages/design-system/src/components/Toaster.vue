<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'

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
  /** Read after a toast's text: how the keyboard reaches its action (F8), e.g. "F8: Undo". */
  actionHint?: (action: string) => string
}

defineProps<Props>()

const { toasts, dismiss, act, pause, resume } = useToast()
const info = computed(() => toasts.value.filter(t => t.tone === 'info'))
const errors = computed(() => toasts.value.filter(t => t.tone === 'error'))

// An action toast's time stops while the pointer is over it or the focus is in it.
const hovered = new Set<number>()
const focused = new Set<number>()
function hold(id: number, set: Set<number>, on: boolean) {
  if (on) set.add(id)
  else set.delete(id)
  if (hovered.has(id) || focused.has(id)) pause(id)
  else resume(id)
}

// F8 (as Radix Toast) takes the keyboard to the newest action; Esc, or running it, gives the
// focus back where it was.
const root = ref<HTMLElement | null>(null)
let returnTo: HTMLElement | null = null

function giveBack() {
  const target = returnTo
  returnTo = null
  if (target?.isConnected) target.focus()
}

function onKeydown(event: KeyboardEvent) {
  if (event.key !== 'F8' || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return
  const buttons = root.value?.querySelectorAll<HTMLElement>('[data-toast-action]')
  const last = buttons?.[buttons.length - 1]
  if (!last) return
  event.preventDefault()
  if (!root.value!.contains(document.activeElement)) returnTo = document.activeElement as HTMLElement | null
  last.focus()
}

function run(id: number) {
  const inside = root.value?.contains(document.activeElement)
  act(id)
  if (inside) giveBack()
}

function onToastKeydown(event: KeyboardEvent) {
  if (event.key !== 'Escape' || !returnTo) return
  event.preventDefault()
  giveBack()
}

function onFocusOut(id: number, event: FocusEvent) {
  if (!(event.currentTarget as HTMLElement).contains(event.relatedTarget as Node | null)) hold(id, focused, false)
}

onMounted(() => window.addEventListener('keydown', onKeydown))
onBeforeUnmount(() => window.removeEventListener('keydown', onKeydown))
</script>

<template>
  <!-- Below 768px the app's bottom bar holds the primary controls: toasts sit above it, and
       above the iOS on-screen keyboard (`--keyboard-inset`, set by the app shell). -->
  <div ref="root" class="pointer-events-none fixed bottom-4 left-1/2 z-70 grid w-max max-w-[calc(100vw-var(--fm-space-xxl))] -translate-x-1/2 font-sans lt-md:bottom-[calc(var(--fm-top-bar-height)+var(--fm-space-xl)+env(safe-area-inset-bottom)+var(--keyboard-inset,0rem))]">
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
        @mouseenter="toast.action && hold(toast.id, hovered, true)"
        @mouseleave="toast.action && hold(toast.id, hovered, false)"
        @focusin="toast.action && hold(toast.id, focused, true)"
        @focusout="toast.action && onFocusOut(toast.id, $event)"
        @keydown="onToastKeydown"
      >
        <span class="min-w-0 flex-1">
          {{ toast.message }}<span v-if="toast.action && actionHint" class="sr-only"> {{ actionHint(toast.action.label) }}</span>
        </span>
        <!-- 44px tall below 768px (DESIGN.md: touch targets). -->
        <Button
          v-if="toast.action"
          variant="ghost"
          size="sm"
          class="lt-md:min-h-11"
          data-toast-action
          @click="run(toast.id)"
        >
          {{ toast.action.label }}
        </Button>
      </div>
    </div>
  </div>
</template>
