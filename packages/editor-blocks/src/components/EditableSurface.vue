<script setup lang="ts">
import { computed, inject, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'

import { blockEditorContextKey } from '../block-editor-context'
import { focusElement, getSelectionOffset, isSelectionCollapsed, setSelectionOffset } from '../contenteditable'
import { matchSlashQuery } from '../slash-commands'

const props = withDefaults(defineProps<{
  modelValue: string
  placeholder?: string
  multiline?: boolean
  autofocus?: boolean
  textClass?: string
}>(), {
  placeholder: '',
  multiline: true,
  autofocus: false,
  textClass: 'md3-body-md',
})

const emit = defineEmits<{
  'update:modelValue': [value: string]
  enter: [offset: number]
  shiftEnter: [offset: number]
  backspaceEmpty: []
  deleteBlock: []
  slashChange: [payload: { active: boolean, query: string, rect: DOMRect | null }]
  blur: []
  focus: []
}>()

const editor = inject(blockEditorContextKey, null)
const readonly = computed(() => editor?.readonly.value ?? false)
const root = ref<HTMLElement | null>(null)
const isUnmounting = ref(false)
const isSyncingDom = ref(false)
const isEmpty = computed(() => props.modelValue.length === 0)

function readText(): string {
  return root.value?.innerText.replace(/\u00a0/g, ' ') ?? ''
}

function syncFromDom() {
  const text = readText()
  emit('update:modelValue', text)
  const slash = matchSlashQuery(text)
  const rect = slash.active && root.value ? root.value.getBoundingClientRect() : null
  emit('slashChange', { active: slash.active, query: slash.query, rect })
}

function onInput() {
  if (isSyncingDom.value) return
  syncFromDom()
}

function onFocus() {
  emit('focus')
}

function onBlur() {
  syncFromDom()
  if (!isUnmounting.value) {
    emit('blur')
  }
}

// Tab is left to the browser: focus moves on, keyboard users are never trapped in a block.
function onKeydown(event: KeyboardEvent) {
  if (editor?.menuKeydown(event)) return
  if (event.key === 'Enter' && !event.shiftKey) {
    event.preventDefault()
    const offset = getSelectionOffset(root.value!)
    emit('enter', offset)
    return
  }

  if (event.key === 'Enter' && event.shiftKey && props.multiline) {
    event.preventDefault()
    emit('shiftEnter', getSelectionOffset(root.value!))
    return
  }

  if (event.key === 'Backspace' && readText().length === 0) {
    event.preventDefault()
    emit('backspaceEmpty')
    return
  }

  if (event.key === 'Delete' && readText().length > 0 && root.value && isSelectionCollapsed(root.value)) {
    event.preventDefault()
    emit('deleteBlock')
  }
}

function writeDom(value: string, preserveOffset = false) {
  if (!root.value) return
  const offset = preserveOffset ? getSelectionOffset(root.value) : value.length
  isSyncingDom.value = true
  root.value.innerText = value
  nextTick(() => {
    // Placing a caret in a contenteditable focuses it: only an edited surface keeps its caret
    // (an opened note must not take the focus from the page, UI-3 skip link).
    if (document.activeElement === root.value)
      setSelectionOffset(root.value!, offset)
    isSyncingDom.value = false
  })
}

watch(
  () => props.modelValue,
  (value, previous) => {
    if (!root.value || readText() === value) return
    writeDom(value, previous !== undefined)
  },
)

onMounted(() => {
  writeDom(props.modelValue)
  if (props.autofocus) {
    nextTick(() => focusElement(root.value, props.modelValue.length))
  }
})

onBeforeUnmount(() => {
  isUnmounting.value = true
})

defineExpose({
  focus(offset?: number) {
    if (!root.value) return
    if (document.activeElement === root.value) {
      if (offset !== undefined) {
        requestAnimationFrame(() => setSelectionOffset(root.value!, offset))
      }
      return
    }
    focusElement(root.value, offset)
  },
  getOffset() {
    return root.value ? getSelectionOffset(root.value) : 0
  },
})
</script>

<template>
  <div class="relative w-full">
    <div
      ref="root"
      :contenteditable="readonly ? undefined : 'true'"
      :role="readonly ? undefined : 'textbox'"
      :tabindex="readonly ? undefined : 0"
      class="editable-surface min-w-0 whitespace-pre-wrap break-words outline-none"
      :class="[textClass, { 'is-empty': isEmpty }]"
      :data-placeholder="placeholder"
      @input="onInput"
      @keydown="onKeydown"
      @focus="onFocus"
      @blur="onBlur"
    />
  </div>
</template>

<style scoped>
.editable-surface.is-empty:empty::before,
.editable-surface.is-empty:not(:focus):has(br:only-child)::before {
  content: attr(data-placeholder);
  color: var(--fm-placeholder);
  pointer-events: none;
}
</style>
