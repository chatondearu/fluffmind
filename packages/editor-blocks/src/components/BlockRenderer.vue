<script setup lang="ts">
import { computed } from 'vue'

import { getBlockDefinition } from '../registry'
import { registerDefaultBlocks } from '../register-defaults'
import type { BlockNode } from '../types'

registerDefaultBlocks()

const props = defineProps<{
  block: BlockNode
  index: number
}>()

const emit = defineEmits<{
  update: [block: BlockNode]
  enter: [offset: number]
  splitLine: [line: string, offset: number]
  shiftEnter: [offset: number]
  tab: [event?: KeyboardEvent]
  shiftTab: [event?: KeyboardEvent]
  backspaceEmpty: []
  deleteBlock: []
  navigate: [direction: 'up' | 'down']
  /** A callout's Enter on its empty last line: a text block after the callout. */
  exit: []
  slashChange: [payload: { active: boolean, query: string, rect: DOMRect | null }]
  blur: []
  focus: []
}>()

const component = computed(() => {
  const def = getBlockDefinition(props.block.type)
  if (def) {
    return def.component
  }
  return getBlockDefinition('fallback')!.component
})

function onUpdate(next: BlockNode) {
  emit('update', next)
}
</script>

<template>
  <component
    :is="component"
    :block="block"
    :index="index"
    @update="onUpdate"
    @enter="emit('enter', $event)"
    @split-line="(line: string, offset: number) => emit('splitLine', line, offset)"
    @shift-enter="emit('shiftEnter', $event)"
    @tab="emit('tab', $event)"
    @shift-tab="emit('shiftTab', $event)"
    @backspace-empty="emit('backspaceEmpty')"
    @delete-block="emit('deleteBlock')"
    @navigate="emit('navigate', $event)"
    @exit="emit('exit')"
    @slash-change="emit('slashChange', $event)"
    @blur="emit('blur')"
    @focus="emit('focus')"
  />
</template>
