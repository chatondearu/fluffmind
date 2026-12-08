<script setup lang="ts">
import { FluffmindCheckbox, FluffmindTextField } from '@fluffmind/design-system/src/components'
import { computed, inject, onMounted, onUnmounted, ref } from 'vue'

import { blockEditorContextKey } from '../../block-editor-context'
import { useEditorT } from '../../editor-i18n'
import type { BlockNode } from '../../types'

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
const root = ref<HTMLElement | null>(null)
const readonly = computed(() => editor?.readonly.value ?? false)

const url = computed({
  get: () => props.block.url ?? '',
  set: (value: string) => emit('update', { ...props.block, url: value }),
})

const alt = computed({
  get: () => props.block.alt ?? '',
  set: (value: string) => emit('update', { ...props.block, alt: value }),
})

// An image needs alt text, or to be marked decorative (`![](url)`: empty alt on purpose).
// The mark is kept while the note is open; on disk both read as an empty alt.
const decorative = ref(false)
const missingAlt = computed(() => Boolean(url.value.trim()) && !alt.value.trim() && !decorative.value)

const hasUrl = computed(() => Boolean(url.value.trim()))

onMounted(() => {
  editor?.registerSurface(props.block.id, {
    focus: () => root.value?.querySelector<HTMLInputElement>('input')?.focus(),
    getOffset: () => 0,
  })
})

onUnmounted(() => {
  editor?.unregisterSurface(props.block.id)
})

function onKeydown(event: KeyboardEvent) {
  if (event.key === 'Enter' && !event.shiftKey) {
    event.preventDefault()
    emit('enter', 0)
  }
}

function setDecorative(value: boolean) {
  decorative.value = value
  if (value) alt.value = ''
}
</script>

<template>
  <div
    ref="root"
    class="flex flex-col gap-2 rounded-lg border border-hairline p-3"
    @focusin="emit('focus')"
    @focusout="emit('blur')"
    @keydown="onKeydown"
  >
    <img
      v-if="hasUrl"
      :src="url"
      :alt="alt"
      class="max-h-64 max-w-full rounded object-contain"
    >
    <p
      v-else
      class="md3-body-sm"
    >
      {{ t('image.empty') }}
    </p>
    <template v-if="!readonly">
      <FluffmindTextField v-model="url" type="url" :label="t('image.url')" :placeholder="t('image.urlPlaceholder')" />
      <FluffmindTextField
        v-model="alt"
        :label="t('image.alt')"
        :placeholder="t('image.altPlaceholder')"
        :disabled="decorative"
        :error="missingAlt ? t('image.altMissing') : undefined"
      />
      <FluffmindCheckbox :model-value="decorative" :label="t('image.decorative')" @update:model-value="setDecorative(!!$event)" />
    </template>
  </div>
</template>
