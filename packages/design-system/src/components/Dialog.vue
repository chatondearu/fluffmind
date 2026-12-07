<script setup lang="ts">
import {
  DialogClose,
  DialogContent,
  DialogDescription,
  DialogOverlay,
  DialogPortal,
  DialogRoot,
  DialogTitle,
} from 'reka-ui'

import IconButton from './IconButton.vue'

// The one modal dialog (Reka: focus trapped inside, Esc and the backdrop close it, focus
// returns to what opened it). The body is a form, so Enter submits: put the primary
// action in `#actions` as a `type="submit"` button and handle `@submit`.
interface Props {
  title: string
  description?: string
  /** Accessible name of the × button; apps pass their translated "Close". */
  closeLabel: string
}

withDefaults(defineProps<Props>(), {
  description: '',
})

const open = defineModel<boolean>('open', { default: false })

const emit = defineEmits<{
  submit: []
}>()
</script>

<template>
  <DialogRoot v-model:open="open">
    <DialogPortal>
      <DialogOverlay class="fixed inset-0 z-60 bg-scrim" />
      <DialogContent
        class="fixed left-1/2 top-1/2 z-61 max-h-[calc(100dvh-var(--fm-space-xxl))] w-[min(30rem,calc(100vw-var(--fm-space-xxl)))] overflow-auto rounded-lg bg-canvas text-charcoal font-sans shadow-modal -translate-x-1/2 -translate-y-1/2"
      >
        <form class="contents" @submit.prevent="emit('submit')">
          <div class="p-6">
            <DialogTitle class="m-0 mb-4 pr-8 text-h3 font-semibold text-ink">
              {{ title }}
            </DialogTitle>
            <DialogDescription v-if="description" class="m-0 mb-4 text-ui text-slate">
              {{ description }}
            </DialogDescription>
            <div class="grid gap-4">
              <slot />
            </div>
          </div>
          <div v-if="$slots.actions" class="flex flex-wrap justify-end gap-2 px-6 pb-6">
            <slot name="actions" />
          </div>
        </form>
        <DialogClose as-child>
          <IconButton :label="closeLabel" class="absolute right-3 top-3">
            <span class="i-lucide-x" aria-hidden="true" />
          </IconButton>
        </DialogClose>
      </DialogContent>
    </DialogPortal>
  </DialogRoot>
</template>
