<script setup lang="ts">
import { BlockEditor, createEmptyBlock, stripTrailingEmptyBlocks } from '@fluffmind/editor-blocks'
import type { BlockNode } from '@fluffmind/editor-blocks'
import { useI18n } from 'vue-i18n'

import { sanitizeFolderFromQuery } from '../../utils/note-document'

const { t } = useI18n()
const route = useRoute()
const folderPrefix = computed(() => sanitizeFolderFromQuery(route.query.folder))

const noteId = ref('new')
const isNew = ref(true)
const title = ref(t('note.untitled'))
const blocks = ref<BlockNode[]>([createEmptyBlock('paragraph')])
const inlinePromptOpen = ref(false)
const inlinePromptKind = ref<'link' | 'wikilink'>('link')
let inlinePromptConfirm: ((value: string | null) => void) | null = null

const inlinePromptTitle = computed(() =>
  inlinePromptKind.value === 'link' ? t('note.linkUrl') : t('note.wikilinkTarget'),
)
const inlinePromptPlaceholder = computed(() =>
  inlinePromptKind.value === 'link' ? 'https://…' : t('note.wikilinkPlaceholder'),
)

function onInlinePrompt(payload: {
  kind: 'link' | 'wikilink'
  confirm: (value: string | null) => void
}) {
  inlinePromptKind.value = payload.kind
  inlinePromptConfirm = payload.confirm
  inlinePromptOpen.value = true
}

function onInlinePromptConfirm(value: string) {
  inlinePromptConfirm?.(value)
}

watch(inlinePromptOpen, (open) => {
  if (!open) {
    // Closing without confirm still settles the pending Promise.
    // The controller ignores this when submit already settled the request.
    inlinePromptConfirm?.(null)
    inlinePromptConfirm = null
  }
})

const { status, errorMessage } = useNoteAutosave({
  noteId,
  title,
  blocks,
  isNew,
  folderPrefix,
  async onCreated(id) {
    await navigateTo(`/notes/${id}`, { replace: true })
  },
})

onBeforeUnmount(() => {
  blocks.value = stripTrailingEmptyBlocks(blocks.value)
})
</script>

<template>
  <main class="md3-page max-w-3xl">
    <div class="mb-6 flex items-center justify-end gap-4">
      <span class="md3-label-md">
        <template v-if="folderPrefix">
          {{ t('note.folderPrefix', { folder: folderPrefix }) }} ·
        </template>
        <template v-if="status === 'saving'">{{ t('note.saving') }}</template>
        <template v-else-if="status === 'saved'">{{ t('note.saved') }}</template>
        <template v-else-if="status === 'error'">{{ t('note.error') }}</template>
      </span>
    </div>

    <NoteTitleField v-model="title" />

    <BlockEditor
      v-model="blocks"
      @inline-prompt="onInlinePrompt"
    />

    <p v-if="errorMessage" class="mt-4 text-sm text-error">
      {{ errorMessage }}
    </p>

    <PromptDialog
      v-model:open="inlinePromptOpen"
      :title="inlinePromptTitle"
      :placeholder="inlinePromptPlaceholder"
      @confirm="onInlinePromptConfirm"
    />
  </main>
</template>
