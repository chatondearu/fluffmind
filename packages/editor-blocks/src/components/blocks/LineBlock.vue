<script setup lang="ts">
import { computed, inject, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'

import { blockEditorContextKey } from '../../block-editor-context'
import { getSelectionOffset, isSelectionCollapsed, setSelectionOffset } from '../../contenteditable'
import { useEditorT } from '../../editor-i18n'
import { pastedFiles } from '../../files'
import { writeInlinesToDom } from '../../inline-dom'
import { inlinesToMarkdown, inlinesToPlainText } from '../../inlines'
import { blockToLine, insertLink, lineInlines, linePreview, lineToBlock, toggleWrap } from '../../line-block'
import { isListBlock, orderedListNumber } from '../../list-utils'
import { matchSlashQuery } from '../../slash-commands'
import type { BlockNode } from '../../types'

// A live-preview line (PRD-044 decision 3): text, heading, list item, to-do or quote. Not
// focused, it shows its rendered inlines; focused, its whole Markdown line, as plain text,
// whose prefix sets the type on every keystroke. The DOM is written by hand (text nodes),
// never from note content as HTML.
const props = defineProps<{
  block: BlockNode
  index: number
}>()

const emit = defineEmits<{
  update: [block: BlockNode]
  splitLine: [line: string, offset: number]
  tab: [event: KeyboardEvent]
  shiftTab: [event: KeyboardEvent]
  backspaceEmpty: []
  navigate: [direction: 'up' | 'down']
  slashChange: [payload: { active: boolean, query: string, rect: DOMRect | null }]
  blur: []
  focus: []
}>()

const editor = inject(blockEditorContextKey, null)
const t = useEditorT()
const root = ref<HTMLElement | null>(null)
const raw = ref(false)

const readonly = computed(() => editor?.readonly.value ?? false)
const number = computed(() => {
  const blocks = editor?.blocks.value ?? [props.block]
  return orderedListNumber(blocks, Math.max(0, blocks.findIndex(b => b.id === props.block.id)))
})
const plain = computed(() => inlinesToPlainText(lineInlines(props.block)))
const placeholder = computed(() => t(`placeholder.${props.block.type === 'heading' ? `heading${Math.min(3, props.block.level ?? 1)}` : props.block.type}`))
const menu = computed(() => editor?.menu.value?.blockId === props.block.id ? editor.menu.value : null)

function domText(): string {
  return (root.value?.textContent ?? '').replace(/ /g, ' ')
}

function render() {
  if (!root.value) return
  writeInlinesToDom(root.value, lineInlines(props.block), linePreview(props.block, editor?.preview.value))
}

/** Shows the raw line, the caret at `offset` (the end when undefined). */
function showLine(offset?: number) {
  if (!root.value) return
  const line = blockToLine(props.block, number.value)
  root.value.textContent = line
  setSelectionOffset(root.value, offset === undefined ? line.length : Math.min(offset, line.length))
}

function onFocus() {
  if (readonly.value) return
  raw.value = true
  showLine()
  emit('focus')
}

function onBlur() {
  raw.value = false
  render()
  emit('blur')
}

// A change from elsewhere (slash command, Turn into, a checkbox) rewrites the focused line;
// the line's own keystrokes already are in the DOM.
watch(() => [props.block, number.value, editor?.preview.value] as const, () => {
  if (!raw.value) return render()
  const typed = lineToBlock(domText(), props.block)
  if (blockToLine(typed, number.value) !== blockToLine(props.block, number.value)) showLine()
})

function onInput(event: Event) {
  const line = domText()
  const next = lineToBlock(line, props.block)
  emit('update', next)
  const slash = matchSlashQuery(inlinesToMarkdown(lineInlines(next)))
  emit('slashChange', { active: slash.active, query: slash.query, rect: slash.active ? root.value!.getBoundingClientRect() : null })
  if ((event as InputEvent).isComposing) return
  const caret = getSelectionOffset(root.value!)
  if (line.slice(caret - 2, caret) === '[[' && line.slice(caret, caret + 2) !== ']]') void pickWikilink(caret - 2)
}

/** `[[` typed: the app's link picker chooses a note or a vault file, whose link replaces the brackets. */
async function pickWikilink(at: number) {
  const link = await editor?.requestInlinePrompt('reference')
  const el = root.value
  if (!link || !el) return
  el.focus()
  const line = domText()
  if (line.slice(at, at + 2) !== '[[') return
  const next = insertLink(line, at, link)
  el.textContent = next.line
  setSelectionOffset(el, next.caret)
  emit('update', lineToBlock(next.line, props.block))
}

const MARKS: Record<string, string> = { b: '**', i: '*', e: '`' }

function wrapSelection(marker: string) {
  const el = root.value!
  const selection = window.getSelection()
  if (!selection?.rangeCount) return
  const range = selection.getRangeAt(0)
  const pre = range.cloneRange()
  pre.selectNodeContents(el)
  pre.setEnd(range.startContainer, range.startOffset)
  const from = pre.toString().length
  const next = toggleWrap(domText(), from, from + range.toString().length, marker)
  el.textContent = next.line
  setSelectionOffset(el, next.to)
  emit('update', lineToBlock(next.line, props.block))
}

function onKeydown(event: KeyboardEvent) {
  if (editor?.menuKeydown(event)) return
  const el = root.value!
  const mod = (event.metaKey || event.ctrlKey) && !event.altKey
  const key = event.key.toLowerCase()
  if (mod && key === '/') {
    event.preventDefault()
    editor?.openBlockMenu(props.block.id, el.getBoundingClientRect())
    return
  }
  if (mod && !event.shiftKey && MARKS[key]) {
    event.preventDefault()
    wrapSelection(MARKS[key]!)
    return
  }
  const line = domText()
  const caret = getSelectionOffset(el)
  if (event.key === 'Enter' && !event.shiftKey) {
    event.preventDefault()
    emit('splitLine', line, caret)
  }
  else if (event.key === 'Enter') {
    event.preventDefault()
    document.execCommand('insertText', false, '\n')
  }
  else if (event.key === 'Backspace' && line === '') {
    event.preventDefault()
    emit('backspaceEmpty')
  }
  else if (event.key === 'ArrowUp' && caret === 0 && isSelectionCollapsed(el)) {
    event.preventDefault()
    emit('navigate', 'up')
  }
  else if (event.key === 'ArrowDown' && caret === line.length && isSelectionCollapsed(el)) {
    event.preventDefault()
    emit('navigate', 'down')
  }
  // Tab indents a list item when it can; otherwise focus moves on (no keyboard trap).
  else if (event.key === 'Tab' && isListBlock(props.block)) {
    if (event.shiftKey) emit('shiftTab', event)
    else emit('tab', event)
  }
}

/**
 * Paste as plain text: no markup from the clipboard enters the note. Files with no text (a
 * screenshot) are uploaded into image lines after this one when the editor can upload.
 */
function onPaste(event: ClipboardEvent) {
  event.preventDefault()
  const files = pastedFiles(event.clipboardData)
  if (files.length && editor?.files.value?.upload) return editor.insertFiles(props.block.id, files, true)
  document.execCommand('insertText', false, event.clipboardData?.getData('text/plain') ?? '')
}

/**
 * A click on a rendered line edits it with the caret at the end (the raw line has other
 * offsets than what was clicked); a click on one of its links opens it (the shell's click
 * handler) instead.
 */
function onMousedown(event: MouseEvent) {
  if (raw.value || readonly.value || event.button !== 0) return
  event.preventDefault()
  if (!(event.target as Element).closest('a')) root.value?.focus()
}

function toggle(event: Event) {
  emit('update', { ...props.block, checked: (event.target as HTMLInputElement).checked })
}

onMounted(() => {
  render()
  editor?.registerSurface(props.block.id, {
    focus: (offset?: number) => {
      const el = root.value
      if (!el) return
      if (document.activeElement !== el) el.focus()
      nextTick(() => showLine(offset))
    },
    getOffset: () => root.value ? getSelectionOffset(root.value) : 0,
  })
})

onUnmounted(() => {
  editor?.unregisterSurface(props.block.id)
})
</script>

<template>
  <input
    v-if="block.type === 'taskList'"
    type="checkbox"
    :checked="!!block.checked"
    :disabled="readonly"
    :aria-label="t('block.done', { text: plain })"
    @change="toggle"
  >
  <div
    ref="root"
    class="bt"
    :class="{ raw }"
    data-testid="block-text"
    :contenteditable="readonly ? undefined : 'true'"
    :role="readonly ? undefined : 'textbox'"
    :aria-multiline="readonly ? undefined : 'true'"
    :aria-placeholder="readonly ? undefined : placeholder"
    :data-placeholder="placeholder"
    :aria-haspopup="menu ? 'listbox' : undefined"
    :aria-controls="menu?.listId"
    :aria-activedescendant="menu?.activeId"
    spellcheck="true"
    @focus="onFocus"
    @blur="onBlur"
    @input="onInput"
    @keydown="onKeydown"
    @paste="onPaste"
    @mousedown="onMousedown"
  />
</template>
