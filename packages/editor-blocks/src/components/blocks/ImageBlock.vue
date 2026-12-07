<script setup lang="ts">
import { FluffmindTextField } from '@fluffmind/design-system/src/components'
import { computed, inject, onMounted, onUnmounted, ref } from 'vue'

import { blockEditorContextKey } from '../../block-editor-context'
import type { BlockNode } from '../../types'

const props = defineProps<{
  block: BlockNode
  index: number
}>()

const emit = defineEmits<{
  update: [block: BlockNode]
  enter: [offset: number]
  shiftEnter: [offset: number]
  backspaceEmpty: []
  deleteBlock: []
  slashChange: [payload: { active: boolean, query: string, rect: DOMRect | null }]
  blur: []
  focus: []
}>()

const editor = inject(blockEditorContextKey, null)
const root = ref<HTMLElement | null>(null)

const url = computed({
  get: () => props.block.url ?? '',
  set: (value: string) => emit('update', { ...props.block, url: value }),
})

const alt = computed({
  get: () => props.block.alt ?? '',
  set: (value: string) => emit('update', { ...props.block, alt: value }),
})

const hasUrl = computed(() => Boolean(url.value.trim()))

onMounted(() => {
  editor?.registerSurface(props.block.id, {
    focus: () => root.value?.querySelector<HTMLInputElement>('input')?.focus(),
    getOffset: () => 0,
  })
})

onUnmounted(() => {
  editor?.unregisterSurface(props.block.id)
})

function onKeydown(event: KeyboardEvent) {
  if (event.key === 'Enter' && !event.shiftKey) {
    event.preventDefault()
    emit('enter', 0)
  }
}
</script>

<template>
  <div
    ref="root"
    class="flex flex-col gap-2 rounded-lg border border-hairline p-3"
    @focusin="emit('focus')"
    @focusout="emit('blur')"
    @keydown="onKeydown"
  >
    <img
      v-if="hasUrl"
      :src="url"
      :alt="alt"
      class="max-h-64 max-w-full rounded object-contain"
    >
    <p
      v-else
      class="md3-body-sm"
    >
      Aucune image — renseignez une URL
    </p>
    <FluffmindTextField v-model="url" type="url" label="URL" placeholder="https://…" />
    <FluffmindTextField v-model="alt" label="Texte alternatif" placeholder="Description" />
  </div>
</template>
