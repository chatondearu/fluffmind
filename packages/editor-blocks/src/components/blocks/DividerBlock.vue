<script setup lang="ts">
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
  deleteBlock: []
  navigate: [direction: 'up' | 'down']
  blur: []
  focus: []
}>()

const editor = inject(blockEditorContextKey, null)
const root = ref<HTMLElement | null>(null)
const readonly = computed(() => editor?.readonly.value ?? false)

onMounted(() => {
  editor?.registerSurface(props.block.id, {
    focus: () => root.value?.focus(),
    getOffset: () => 0,
  })
})

onUnmounted(() => {
  editor?.unregisterSurface(props.block.id)
})

function onKeydown(event: KeyboardEvent) {
  if (editor?.menuKeydown(event)) return
  if (event.key === 'Enter') {
    event.preventDefault()
    emit('enter', 0)
  }
  else if (event.key === 'Backspace' || event.key === 'Delete') {
    event.preventDefault()
    emit('deleteBlock')
  }
  else if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
    event.preventDefault()
    emit('navigate', event.key === 'ArrowUp' ? 'up' : 'down')
  }
  else if (event.key === '/' && (event.metaKey || event.ctrlKey)) {
    event.preventDefault()
    editor?.openBlockMenu(props.block.id, root.value!.getBoundingClientRect())
  }
}
</script>

<template>
  <!-- A divider is focusable (Enter adds a block after it, Backspace removes it). -->
  <div
    ref="root"
    role="separator"
    :tabindex="readonly ? undefined : 0"
    @keydown="readonly || onKeydown($event)"
    @focus="emit('focus')"
    @blur="emit('blur')"
  />
</template>
