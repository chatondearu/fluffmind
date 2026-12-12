<script setup lang="ts">
import { computed, inject, onMounted, onUnmounted, ref, shallowRef, watch } from 'vue'

import { blockPlainText, setBlockPlainText } from '../../block-text'
import { blockEditorContextKey } from '../../block-editor-context'
import type { HighlightToken } from '../../code-highlight'
import { useEditorT } from '../../editor-i18n'
import type { BlockNode } from '../../types'
import EditableSurface from '../EditableSurface.vue'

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
const surface = ref<InstanceType<typeof EditableSurface> | null>(null)
const focused = ref(false)

const text = computed({
  get: () => blockPlainText(props.block),
  set: (value: string) => emit('update', setBlockPlainText(props.block, value)),
})

/** The host's last answer, one token array per line; null: plain text. */
const lines = shallowRef<HighlightToken[][] | null>(null)
let asked = 0

// Unfocused, ask the host for the current text; only the latest question's answer counts.
watch([text, () => props.block.lang ?? null, focused, () => editor?.highlight.value], async ([code, lang, isFocused, host]) => {
  const question = ++asked
  if (!host) lines.value = null
  if (!host || isFocused) return
  const answer = await host(code, lang).catch(() => null)
  if (question === asked) lines.value = answer
}, { immediate: true })

// The colours show over the editable text only while unfocused and for this very text (an answer
// for an older text never shows); the editable text stays the one that is selected and copied.
const highlighted = computed(() => !focused.value && !!lines.value && lines.value.map(line => line.map(token => token.text).join('')).join('\n') === text.value)
const lineCount = computed(() => text.value.split('\n').length)
// The gutter's room is kept while focused, so the text does not move when focus enters.
const numbered = computed(() => !!lines.value && lineCount.value > 1)

function onFocus() {
  focused.value = true
  emit('focus')
}

function onBlur() {
  focused.value = false
  emit('blur')
}

onMounted(() => {
  editor?.registerSurface(props.block.id, {
    focus: (offset?: number) => surface.value?.focus(offset),
    getOffset: () => surface.value?.getOffset() ?? 0,
  })
})

onUnmounted(() => {
  editor?.unregisterSurface(props.block.id)
})
</script>

<template>
  <div
    class="code-block"
    :class="{ 'is-highlighted': highlighted, 'is-numbered': numbered }"
    :style="numbered ? { '--code-digits': String(lineCount).length } : undefined"
    data-testid="code-block"
  >
    <EditableSurface
      ref="surface"
      v-model="text"
      :placeholder="t('placeholder.code')"
      text-class="code-text"
      @enter="emit('enter', $event)"
      @shift-enter="emit('shiftEnter', $event)"
      @backspace-empty="emit('backspaceEmpty')"
      @delete-block="emit('deleteBlock')"
      @slash-change="emit('slashChange', $event)"
      @blur="onBlur"
      @focus="onFocus"
    />
    <!-- Drawn over the (then transparent) editable text: clicks, selection and copy go through to it. -->
    <div v-if="highlighted" class="code-layer" aria-hidden="true">
      <div v-for="(line, i) in lines" :key="i" class="code-line">
        <span v-if="numbered" class="code-number">{{ i + 1 }}</span>
        <span class="code-text"><span v-for="(token, j) in line" :key="j" :class="token.role ? `syntax-${token.role}` : undefined">{{ token.text }}</span></span>
      </div>
    </div>
  </div>
</template>

<style scoped>
/* DESIGN.md `code-block`, colours from the `syntax` roles. Tokens only. */
.code-block {
  --code-gutter: calc(var(--code-digits, 1) * 1ch + 2 * var(--fm-space-xs));
  position: relative;
  padding: var(--fm-space-sm);
  border-radius: var(--fm-radius-md);
  background: var(--fm-surface);
  color: var(--fm-charcoal);
  font-family: var(--fm-font-mono);
  font-size: var(--fm-text-ui);
  line-height: 1.6;
}
.code-block :deep(.code-text) { white-space: pre-wrap; overflow-wrap: break-word; }
.code-block.is-numbered :deep(.editable-surface) { padding-left: var(--code-gutter); }
.code-block.is-highlighted :deep(.editable-surface) { color: transparent; }
.code-layer { position: absolute; inset: var(--fm-space-sm); overflow: hidden; pointer-events: none; user-select: none; }
.code-line { display: flex; min-height: 1.6em; }
.code-line > .code-text { flex: 1; min-width: 0; }
.code-number { flex: none; width: var(--code-gutter); padding: 0 var(--fm-space-xs); text-align: right; color: var(--fm-slate); }
.syntax-heading { color: var(--fm-primary); font-weight: 600; }
.syntax-link { color: var(--fm-link-pressed); }
.syntax-code { color: var(--fm-tag-red-fg); }
.syntax-quote, .syntax-url { color: var(--fm-slate); }
.syntax-mark { color: var(--fm-slate); font-weight: 400; }
.syntax-comment { color: var(--fm-slate); font-style: italic; }
.syntax-lang, .syntax-function { color: var(--fm-tag-blue-fg); }
.syntax-key, .syntax-number { color: var(--fm-tag-orange-fg); }
.syntax-string { color: var(--fm-tag-green-fg); }
.syntax-keyword { color: var(--fm-tag-purple-fg); }
.syntax-type { color: var(--fm-tag-yellow-fg); }
.syntax-list { color: var(--fm-primary); }
@media (max-width: 47.99rem) {
  /* DESIGN.md § Responsive: no line numbers below 768px. */
  .code-block.is-numbered :deep(.editable-surface) { padding-left: 0; }
  .code-number { display: none; }
}
</style>
