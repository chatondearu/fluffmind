<script setup lang="ts">
import { computed, inject, onMounted, onUnmounted, ref } from 'vue'

import { blockEditorContextKey } from '../../block-editor-context'
import { useEditorT } from '../../editor-i18n'
import { fileView } from '../../files'
import { imageBlockKey, imageBlockName } from '../../image-block'
import type { BlockNode } from '../../types'
import AttachmentChip from './AttachmentChip.vue'

// A line that is only a link to a vault file (ADR-029 § 6, PRD-048 § 6): an attachment chip.
// Its root is the block's keyboard surface, with the image block's keys (owner, 2026-12-11);
// the link inside opens the file (a click, or Tab then Enter). Its text and target are edited
// in Markdown mode.
const props = defineProps<{
  block: BlockNode
  index: number
}>()

const emit = defineEmits<{
  enter: [offset: number]
  deleteBlock: []
  navigate: [direction: 'up' | 'down']
  blur: []
  focus: []
}>()

const editor = inject(blockEditorContextKey, null)
const t = useEditorT()
const root = ref<HTMLElement | null>(null)
const readonly = computed(() => editor?.readonly.value ?? false)

const view = computed(() => fileView(props.block.url ?? '', !!props.block.embed, editor?.files.value))
/** The link text, else the file name. */
const name = computed(() => imageBlockName(props.block.url ?? '', props.block.alt ?? ''))
/** The group's name ("File: Quote.pdf"); the link inside says the size too. */
const label = computed(() => t('file.label', { name: name.value }))
const menu = computed(() => editor?.menu.value?.blockId === props.block.id ? editor.menu.value : null)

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
  const onRoot = event.target === root.value
  const action = imageBlockKey(event, onRoot)
  // On the link, only ⌘/: its Enter opens the file.
  if (!action || (!onRoot && action !== 'menu')) return
  event.preventDefault()
  // A held Backspace that just emptied the line below never goes on to delete the chip.
  if (action === 'delete' && event.repeat) return
  if (action === 'menu') editor?.openBlockMenu(props.block.id, root.value!.getBoundingClientRect())
  // The block's text is its link text: at its end, so nothing moves to the new line.
  else if (action === 'enter') emit('enter', (props.block.alt ?? '').length)
  else if (action === 'delete') emit('deleteBlock')
  else emit('navigate', action)
}
</script>

<template>
  <div
    ref="root"
    class="file-block"
    :tabindex="readonly ? undefined : 0"
    :role="readonly ? undefined : 'group'"
    :aria-label="readonly ? undefined : label"
    :aria-controls="menu?.listId"
    :aria-activedescendant="menu?.activeId"
    data-testid="file-block"
    @focusin="emit('focus')"
    @focusout="emit('blur')"
    @keydown="readonly || onKeydown($event)"
  >
    <AttachmentChip :name="name" :view="view" />
  </div>
</template>
