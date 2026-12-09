<script setup lang="ts">
import { FluffmindSelect } from '@fluffmind/design-system/src/components'
import { computed, inject, nextTick, onMounted, onUnmounted, ref, useId, watch } from 'vue'

import { blockEditorContextKey } from '../../block-editor-context'
import { createEmptyBlock } from '../../block-text'
import { CALLOUT_TYPES, calloutColor, calloutType, type CalloutFold, type CalloutType } from '../../callouts'
import { getSelectionOffset, isSelectionCollapsed, setSelectionOffset } from '../../contenteditable'
import { useEditorT } from '../../editor-i18n'
import { writeInlinesToDom } from '../../inline-dom'
import { parseInlineMarkdown } from '../../inlines'
import type { BlockNode } from '../../types'
import BlockEditor from '../BlockEditor.vue'

// A callout (`> [!note] Title`), or a quote holding more than paragraphs: a header (type icon,
// title, fold toggle, type and fold pickers) over its blocks, edited by a nested editor.
const props = defineProps<{
  block: BlockNode
  index: number
}>()

const emit = defineEmits<{
  update: [block: BlockNode]
  navigate: [direction: 'up' | 'down']
  exit: []
  blur: []
  focus: []
}>()

// Obsidian's icons (Lucide), spelled out for UnoCSS.
const ICONS: Record<CalloutType, string> = {
  note: 'i-lucide-pencil',
  abstract: 'i-lucide-clipboard-list',
  info: 'i-lucide-info',
  todo: 'i-lucide-circle-check',
  tip: 'i-lucide-flame',
  success: 'i-lucide-check',
  question: 'i-lucide-circle-help',
  warning: 'i-lucide-triangle-alert',
  failure: 'i-lucide-x',
  danger: 'i-lucide-zap',
  bug: 'i-lucide-bug',
  example: 'i-lucide-list',
  quote: 'i-lucide-quote',
}

const editor = inject(blockEditorContextKey, null)
const t = useEditorT()
const bodyId = useId()
const titleEl = ref<HTMLElement | null>(null)
const body = ref<InstanceType<typeof BlockEditor> | null>(null)
const rawTitle = ref(false)

const readonly = computed(() => editor?.readonly.value ?? false)
/** Undefined: a plain quote, no header. */
const kind = computed(() => props.block.calloutKind)
const fold = computed<CalloutFold>(() => props.block.fold ?? '')
// Starts as the fold marker says; the toggle never rewrites the marker.
const open = ref(fold.value !== '-')
const shown = computed(() => open.value || !fold.value)

// The kind is the Markdown keyword (`> [!tip]`), shown as is; one not in the list stays first.
const kindOptions = computed(() => {
  const types = Object.keys(CALLOUT_TYPES)
  const current = kind.value
  return [...(current && !types.includes(current) ? [current] : []), ...types].map(value => ({ value, label: value }))
})
const foldOptions = computed(() => [
  { value: 'none', label: t('callout.foldNone') },
  { value: '+', label: t('callout.foldOpen') },
  { value: '-', label: t('callout.foldClosed') },
])
const placeholder = computed(() => kind.value ? kind.value.charAt(0).toUpperCase() + kind.value.slice(1) : '')

// An empty callout shows one line to type in; it is part of the note once it has text.
const emptyLine = createEmptyBlock('paragraph')
const children = computed({
  get: () => props.block.children?.length ? props.block.children : [emptyLine],
  set: (next: BlockNode[]) => emit('update', { ...props.block, children: next }),
})

function setKind(value: string) {
  emit('update', { ...props.block, calloutKind: value })
}

function setFold(value: string) {
  const next = (value === 'none' ? '' : value) as CalloutFold
  open.value = next !== '-'
  emit('update', { ...props.block, fold: next })
}

function renderTitle() {
  if (titleEl.value && !rawTitle.value)
    writeInlinesToDom(titleEl.value, props.block.text ? parseInlineMarkdown(props.block.text) : [], editor?.preview.value)
}

watch(() => [props.block.text, editor?.preview.value] as const, renderTitle)

/** Focused, the title shows its Markdown as written; else rendered. */
function onTitleFocus() {
  if (readonly.value || !titleEl.value) return
  rawTitle.value = true
  titleEl.value.textContent = props.block.text ?? ''
  setSelectionOffset(titleEl.value, titleEl.value.textContent.length)
  emit('focus')
}

function onTitleBlur() {
  rawTitle.value = false
  renderTitle()
  emit('blur')
}

function onTitleInput() {
  emit('update', { ...props.block, text: (titleEl.value?.textContent ?? '').replace(/\s*\n\s*/g, ' ') })
}

function focusBody(where: 'first' | 'last') {
  open.value = true
  nextTick(() => where === 'first' ? body.value?.focusFirst() : body.value?.focusLast())
}

function onTitleKeydown(event: KeyboardEvent) {
  if (editor?.menuKeydown(event)) return
  const el = titleEl.value!
  const atEnd = getSelectionOffset(el) === (el.textContent ?? '').length && isSelectionCollapsed(el)
  if ((event.metaKey || event.ctrlKey) && !event.altKey && event.key === '/') {
    event.preventDefault()
    editor?.openBlockMenu(props.block.id, el.getBoundingClientRect())
  }
  else if (event.key === 'Enter' || (event.key === 'ArrowDown' && atEnd)) {
    event.preventDefault()
    focusBody('first')
  }
  else if (event.key === 'ArrowUp' && getSelectionOffset(el) === 0 && isSelectionCollapsed(el)) {
    event.preventDefault()
    emit('navigate', 'up')
  }
}

/** A click on the rendered title edits it, the caret at the end (the Markdown has other offsets). */
function onTitleMousedown(event: MouseEvent) {
  if (rawTitle.value || readonly.value || event.button !== 0) return
  event.preventDefault()
  titleEl.value?.focus()
}

/** Paste as plain text on one line: no markup from the clipboard enters the note. */
function onTitlePaste(event: ClipboardEvent) {
  event.preventDefault()
  document.execCommand('insertText', false, (event.clipboardData?.getData('text/plain') ?? '').replace(/\s*\n\s*/g, ' '))
}

/** ↑ on the first block goes to the title; ↓ on the last, out of the callout. */
function onBodyNavigate(direction: 'up' | 'down') {
  if (direction === 'up' && kind.value && !readonly.value) titleEl.value?.focus()
  else emit('navigate', direction)
}

onMounted(() => {
  renderTitle()
  // From above (offset 0) the first line, from below (no offset) the last; a closed callout, its title.
  editor?.registerSurface(props.block.id, {
    focus: (offset?: number) => {
      if (!shown.value) titleEl.value?.focus()
      else focusBody(offset === 0 ? 'first' : 'last')
    },
    getOffset: () => 0,
  })
})

onUnmounted(() => {
  editor?.unregisterSurface(props.block.id)
})
</script>

<template>
  <div
    class="callout"
    :class="{ quote: !kind }"
    :data-color="kind ? calloutColor(kind) : undefined"
    :data-callout="kind ? calloutType(kind) : undefined"
  >
    <div v-if="kind" class="callout-head">
      <span class="callout-icon" :class="ICONS[calloutType(kind)]" aria-hidden="true" />
      <div
        ref="titleEl"
        class="callout-title"
        :contenteditable="readonly ? undefined : 'true'"
        :role="readonly ? undefined : 'textbox'"
        :aria-label="t('callout.title')"
        :data-placeholder="placeholder"
        spellcheck="true"
        @focus="onTitleFocus"
        @blur="onTitleBlur"
        @input="onTitleInput"
        @keydown="onTitleKeydown"
        @paste="onTitlePaste"
        @mousedown="onTitleMousedown"
      />
      <button
        v-if="fold"
        type="button"
        class="callout-fold"
        :aria-expanded="open"
        :aria-controls="bodyId"
        :aria-label="open ? t('callout.collapse') : t('callout.expand')"
        @click="open = !open"
      >
        <span class="i-lucide-chevron-right" aria-hidden="true" />
      </button>
      <div v-if="!readonly" class="callout-tools">
        <FluffmindSelect class="callout-select" :model-value="kind" :options="kindOptions" :aria-label="t('callout.kind')" @update:model-value="setKind" />
        <FluffmindSelect class="callout-select" :model-value="fold || 'none'" :options="foldOptions" :aria-label="t('callout.fold')" @update:model-value="setFold" />
      </div>
    </div>
    <div v-show="shown" :id="bodyId" class="callout-body">
      <BlockEditor
        ref="body"
        v-model="children"
        :autofocus="false"
        @navigate="onBodyNavigate"
        @exit="emit('exit')"
      />
    </div>
  </div>
</template>

<style>
/* Callouts: Obsidian's types on the tag tints (DESIGN.md `tags`). Tokens only. */
.callout {
  --callout-bg: var(--fm-tag-blue-bg);
  --callout-fg: var(--fm-tag-blue-fg);
  margin: var(--fm-space-xxs) 0;
  padding: var(--fm-space-xs) var(--fm-space-sm) var(--fm-space-xs) var(--fm-space-xxl);
  border-left: 0.25rem solid var(--callout-fg);
  border-radius: var(--fm-radius-sm);
  background: var(--callout-bg);
}
.callout[data-color="green"] { --callout-bg: var(--fm-tag-green-bg); --callout-fg: var(--fm-tag-green-fg); }
.callout[data-color="yellow"] { --callout-bg: var(--fm-tag-yellow-bg); --callout-fg: var(--fm-tag-yellow-fg); }
.callout[data-color="orange"] { --callout-bg: var(--fm-tag-orange-bg); --callout-fg: var(--fm-tag-orange-fg); }
.callout[data-color="red"] { --callout-bg: var(--fm-tag-red-bg); --callout-fg: var(--fm-tag-red-fg); }
.callout[data-color="purple"] { --callout-bg: var(--fm-tag-purple-bg); --callout-fg: var(--fm-tag-purple-fg); }
.callout[data-color="gray"] { --callout-bg: var(--fm-tag-gray-bg); --callout-fg: var(--fm-tag-gray-fg); }
.callout.quote { padding-top: 0; padding-bottom: 0; border-left-color: var(--fm-charcoal); border-radius: 0; background: transparent; }
.callout-head { display: flex; flex-wrap: wrap; align-items: center; gap: var(--fm-space-xs); min-height: 2.5rem; color: var(--callout-fg); }
.callout-icon { width: 1rem; height: 1rem; }
.callout-title { min-width: 0; padding: 0.1875rem 0.125rem; font-weight: 600; outline: none; word-break: break-word; }
.callout-title:empty::before { content: attr(data-placeholder); }
.callout-title .wikilink, .callout-title .web-link { color: inherit; text-decoration: underline; }
.callout-fold {
  display: inline-grid;
  place-items: center;
  width: 1.5rem;
  height: 1.5rem;
  padding: 0;
  border: 0;
  border-radius: var(--fm-radius-sm);
  background: transparent;
  color: inherit;
  cursor: pointer;
}
.callout-fold:hover { background: var(--fm-surface-high); }
.callout-fold > span { transition: transform var(--fm-duration) ease-out; }
.callout-fold[aria-expanded="true"] > span { transform: rotate(90deg); }
/* The pickers show while the pointer or the focus is in the callout (one line of their own when narrow). */
.callout-tools { display: none; gap: var(--fm-space-xxs); margin-left: auto; }
.callout-tools .callout-select { white-space: nowrap; }
.callout:hover > .callout-head > .callout-tools,
.callout:focus-within > .callout-head > .callout-tools,
.callout-tools:has([data-state="open"]) { display: flex; }
.callout-body > .blocks { color: var(--fm-charcoal); }
@media (max-width: 47.99rem) {
  .callout { padding-left: var(--fm-space-sm); }
}
</style>
