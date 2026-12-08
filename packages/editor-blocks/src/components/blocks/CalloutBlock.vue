<script setup lang="ts">
import { FluffmindSelect, FluffmindTextField } from '@fluffmind/design-system/src/components'
import { computed, inject, onMounted, onUnmounted, ref } from 'vue'

import { blockEditorContextKey } from '../../block-editor-context'
import { useEditorT } from '../../editor-i18n'
import type { BlockNode, InlineNode } from '../../types'
import InlineRichSurface from '../InlineRichSurface.vue'

const CALLOUT_KINDS = ['note', 'tip', 'info', 'warning', 'important', 'caution', 'success', 'question'] as const
// The kind is the Markdown keyword (`> [!tip]`), shown as is.
const kindOptions = CALLOUT_KINDS.map(value => ({ value, label: value }))

const KIND_STYLES: Record<string, string> = {
  note: 'border-primary/50 bg-primary/5',
  tip: 'border-tertiary/50 bg-tertiary/5',
  info: 'border-secondary/50 bg-secondary/5',
  warning: 'border-error/40 bg-error/5',
  important: 'border-error/50 bg-error/8',
  caution: 'border-error/40 bg-error/5',
  success: 'border-tertiary/50 bg-tertiary/8',
  question: 'border-outline bg-surface-container-low',
}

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
const t = useEditorT()
const bodySurface = ref<InstanceType<typeof InlineRichSurface> | null>(null)

const kind = computed({
  get: () => props.block.calloutKind ?? 'note',
  set: (value: string) => emit('update', { ...props.block, calloutKind: value }),
})

const title = computed({
  get: () => props.block.text ?? '',
  set: (value: string) => emit('update', { ...props.block, text: value }),
})

const inlines = computed({
  get: () => props.block.inlines ?? [{ type: 'text', value: '' }],
  set: (value: InlineNode[]) => emit('update', { ...props.block, inlines: value }),
})

const shellClass = computed(() => KIND_STYLES[kind.value] ?? KIND_STYLES.note)

onMounted(() => {
  editor?.registerSurface(props.block.id, {
    focus: (offset?: number) => bodySurface.value?.focus(offset),
    getOffset: () => bodySurface.value?.getOffset() ?? 0,
  })
})

onUnmounted(() => {
  editor?.unregisterSurface(props.block.id)
})
</script>

<template>
  <div
    class="rounded-lg border-l-4 p-3"
    :class="shellClass"
  >
    <div class="mb-2 flex flex-wrap items-center gap-2">
      <div class="w-36">
        <FluffmindSelect
          v-model="kind"
          :aria-label="t('callout.kind')"
          :options="kindOptions"
        />
      </div>
      <div class="min-w-0 flex-1">
        <FluffmindTextField
          v-model="title"
          :aria-label="t('callout.title')"
          :placeholder="t('callout.title')"
          @focus="emit('focus')"
          @blur="emit('blur')"
        />
      </div>
    </div>
    <InlineRichSurface
      ref="bodySurface"
      v-model:inlines="inlines"
      :placeholder="t('callout.body')"
      @enter="emit('enter', $event)"
      @shift-enter="emit('shiftEnter', $event)"
      @backspace-empty="emit('backspaceEmpty')"
      @delete-block="emit('deleteBlock')"
      @slash-change="emit('slashChange', $event)"
      @blur="emit('blur')"
      @focus="emit('focus')"
    />
  </div>
</template>
