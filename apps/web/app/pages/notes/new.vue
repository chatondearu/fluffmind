<script setup lang="ts">
import { BlockEditor, createEmptyBlock, stripTrailingEmptyBlocks } from '@fluffmind/editor-blocks'
import type { BlockNode } from '@fluffmind/editor-blocks'
import { FluffmindButton, FluffmindDialog, FluffmindTextField } from '@fluffmind/design-system/src/components'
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
const inlinePromptValue = ref('')
let inlinePromptConfirm: ((value: string | null) => void) | null = null

const inlinePromptTitle = computed(() =>
  inlinePromptKind.value === 'link' ? t('note.linkUrl') : t('note.wikilinkTarget'),
)
const inlinePromptPlaceholder = computed(() =>
  inlinePromptKind.value === 'link' ? t('notePage.linkUrlPlaceholder') : t('note.wikilinkPlaceholder'),
)

function onInlinePrompt(payload: {
  kind: 'link' | 'wikilink'
  confirm: (value: string | null) => void
}) {
  inlinePromptKind.value = payload.kind
  inlinePromptConfirm = payload.confirm
  inlinePromptValue.value = ''
  inlinePromptOpen.value = true
}

function onInlinePromptConfirm() {
  const value = inlinePromptValue.value.trim()
  if (!value) return
  inlinePromptConfirm?.(value)
  inlinePromptOpen.value = false
}

watch(inlinePromptOpen, (open) => {
  if (!open) {
    // Closing without confirm still settles the pending Promise.
    // The controller ignores this when submit already settled the request.
    inlinePromptConfirm?.(null)
    inlinePromptConfirm = null
  }
})

const vault = useVaultId().value
const { status, errorMessage } = useNoteAutosave({
  vault,
  noteId,
  title,
  blocks,
  isNew,
  folderPrefix,
  async onCreated(id) {
    await navigateTo(notePath(vault, id), { replace: true })
  },
})

onBeforeUnmount(() => {
  blocks.value = stripTrailingEmptyBlocks(blocks.value)
})
</script>

<template>
  <div class="md3-page max-w-3xl">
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

    <FluffmindDialog
      v-model:open="inlinePromptOpen"
      :title="inlinePromptTitle"
      :close-label="t('common.close')"
      @submit="onInlinePromptConfirm"
    >
      <FluffmindTextField
        v-model="inlinePromptValue"
        :aria-label="inlinePromptTitle"
        :placeholder="inlinePromptPlaceholder"
        autocomplete="off"
      />
      <template #actions>
        <FluffmindButton variant="secondary" @click="inlinePromptOpen = false">
          {{ t('dialog.cancel') }}
        </FluffmindButton>
        <FluffmindButton type="submit" :disabled="!inlinePromptValue.trim()">
          {{ t('dialog.ok') }}
        </FluffmindButton>
      </template>
    </FluffmindDialog>
  </div>
</template>
