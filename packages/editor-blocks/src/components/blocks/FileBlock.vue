<script setup lang="ts">
import { FluffmindTextField } from '@fluffmind/design-system/src/components'
import { computed, inject, nextTick, onMounted, onUnmounted, ref } from 'vue'

import { blockEditorContextKey } from '../../block-editor-context'
import { useEditorT } from '../../editor-i18n'
import { editFileBlock } from '../../embed'
import { fileView } from '../../files'
import { imageBlockKey, imageBlockName } from '../../image-block'
import type { BlockNode } from '../../types'
import AttachmentChip from './AttachmentChip.vue'
import FileActions from './FileActions.vue'

// A line that is only a link to a vault file (ADR-029 § 6, PRD-048 § 6): an attachment chip.
// Its root is the block's keyboard surface, with the image block's keys (owner, 2026-12-11);
// the link inside opens the file (a click, or Tab then Enter). "Edit" shows its link text and
// path, like the image block's form, until focus leaves the block (PRD-048 § 12, decision 1).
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
const t = useEditorT()
const root = ref<HTMLElement | null>(null)
const readonly = computed(() => editor?.readonly.value ?? false)

const view = computed(() => fileView(props.block.url ?? '', !!props.block.embed, editor?.files.value))
/** The link text, else the file name. */
const name = computed(() => imageBlockName(props.block.url ?? '', props.block.alt ?? ''))
/** The group's name ("File: Quote.pdf"); the link inside says the size too. */
const label = computed(() => t('file.label', { name: name.value }))
const menu = computed(() => editor?.menu.value?.blockId === props.block.id ? editor.menu.value : null)

// The line in its own form (Markdown link or wikilink), rewritten from the fields.
const text = computed({
  get: () => props.block.alt ?? '',
  set: (value: string) => emit('update', editFileBlock(props.block, value, props.block.url ?? '')),
})
const path = computed({
  get: () => props.block.url ?? '',
  set: (value: string) => emit('update', editFileBlock(props.block, props.block.alt ?? '', value)),
})

// Only after "Edit"; hidden once focus leaves the block (the image block's rule).
const editing = ref(false)

function onFocusOut() {
  emit('blur')
  setTimeout(() => {
    if (!root.value?.contains(document.activeElement)) editing.value = false
  }, 0)
}

async function edit() {
  editing.value = true
  await nextTick()
  root.value?.querySelector<HTMLInputElement>('input[data-field="text"]')?.focus()
}

onMounted(() => {
  editor?.registerSurface(props.block.id, {
    focus: () => root.value?.focus(),
    getOffset: () => 0,
    edit,
  })
})

onUnmounted(() => {
  editor?.unregisterSurface(props.block.id)
})

function onKeydown(event: KeyboardEvent) {
  if (editor?.menuKeydown(event)) return
  const onRoot = event.target === root.value
  const action = imageBlockKey(event, onRoot)
  // On the link or a field, only ⌘/: the link's Enter opens the file.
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
  <FileActions :block="block" :view="view" :name="name" :focus="() => root?.focus()" :edit="edit">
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
      @focusout="onFocusOut"
      @keydown="readonly || onKeydown($event)"
    >
      <AttachmentChip :name="name" :view="view" />
      <!-- The line's file menu stays off the fields: they keep the browser's own (paste, spelling). -->
      <div v-if="!readonly && editing" class="file-fields" @contextmenu.stop @pointerdown.stop>
        <FluffmindTextField v-model="text" :label="t('file.text')" :placeholder="name" data-field="text" />
        <FluffmindTextField v-model="path" :label="t('file.path')" data-field="path" />
      </div>
    </div>
  </FileActions>
</template>
