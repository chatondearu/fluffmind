<script setup lang="ts">
import { computed, inject, onMounted } from 'vue'

import { blockEditorContextKey } from '../../block-editor-context'
import { useEditorT } from '../../editor-i18n'
import type { BlockNode, InlineNode } from '../../types'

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
const readonly = computed(() => editor?.readonly.value ?? false)

const notes = computed(() => editor?.vaultNotes.value ?? [])

const target = computed(() => props.block.inlines?.find(inline => inline.type === 'wikilink')?.target ?? '')

function setTarget(value: string) {
  const existing = props.block.inlines?.find(inline => inline.type === 'wikilink')
  const note = notes.value.find(item => item.id === value)
  const inlines: InlineNode[] = [{
    type: 'wikilink',
    target: value,
    value: note?.title ?? existing?.alias ?? value,
    alias: note?.title && note.title !== value ? note.title : existing?.alias,
  }]
  emit('update', { ...props.block, inlines })
}

/** The app's link picker (PRD-044 UI-4) chooses the note. */
async function choose() {
  const picked = await editor?.requestInlinePrompt('wikilink')
  if (picked) setTarget(picked)
}

// A new note link block opens the picker at once.
onMounted(() => {
  if (!target.value && !readonly.value) void choose()
})

const label = computed(() => {
  const link = props.block.inlines?.find(inline => inline.type === 'wikilink')
  if (!link?.target) return t('noteLink.choose')
  const note = notes.value.find(item => item.id === link.target)
  return note?.title ?? link.alias ?? link.target
})

const isBroken = computed(() => Boolean(target.value) && !notes.value.some(note => note.id === target.value))
</script>

<template>
  <div
    class="flex flex-wrap items-center gap-2 rounded-xl border border-outline-variant bg-surface-container-low px-3 py-2"
    :class="{ 'border-error/40 opacity-80': isBroken }"
  >
    <span class="md3-label-md shrink-0 text-on-surface-variant">{{ t('noteLink.label') }}</span>
    <button type="button" class="md3-field min-w-0 flex-1 text-left font-mono md3-body-sm" :disabled="readonly" @click="choose">
      {{ target || label }}
    </button>
    <span v-if="target" class="md3-body-sm text-on-surface-variant">{{ label }}</span>
    <a
      v-if="target"
      :href="`/notes/${target}`"
      class="md3-body-sm font-medium text-primary underline decoration-primary/40 underline-offset-2 hover:decoration-primary"
    >
      {{ t('noteLink.open') }}
    </a>
  </div>
</template>
