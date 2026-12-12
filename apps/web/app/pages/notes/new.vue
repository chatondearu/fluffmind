<script setup lang="ts">
import { BlockEditor, createEmptyBlock, provideEditorTranslate, stripTrailingEmptyBlocks } from '@fluffmind/editor-blocks'
import type { BlockNode } from '@fluffmind/editor-blocks'
import { useI18n } from 'vue-i18n'

import { sanitizeFolderFromQuery } from '../../utils/note-document'

const { t } = useI18n()
provideEditorTranslate((key, params) => t(`editor.${key}`, params ?? {}))
const route = useRoute()
const folderPrefix = computed(() => sanitizeFolderFromQuery(route.query.folder))

const noteId = ref('new')
const isNew = ref(true)
const title = ref(t('note.untitled'))
const blocks = ref<BlockNode[]>([createEmptyBlock('paragraph')])
const prompt = ref<{ request: (p: { kind: 'link' | 'wikilink' | 'reference' | 'embed', confirm: (value: string | null) => void }) => void } | null>(null)

const vaultId = useVaultId()
await loadVaults()
const vault = vaultId.value
if (!vault) await navigateTo('/', { replace: true })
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
      @inline-prompt="prompt?.request($event)"
    />

    <p v-if="errorMessage" class="mt-4 text-sm text-error">
      {{ errorMessage }}
    </p>

    <ShellInlinePrompt ref="prompt" />
  </div>
</template>
