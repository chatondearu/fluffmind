<script setup lang="ts">
import {
  BlockEditor,
  createEmptyBlock,
  parseMarkdownToDocument,
  serializeDocument,
  stripTrailingEmptyBlocks,
} from '@fluffmind/editor-blocks'
import type { BlockNode } from '@fluffmind/editor-blocks'
import { FluffmindButton, FluffmindIconButton } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { useNoteAutosave, type EditorMode } from '../../composables/useNoteAutosave'
import { buildNoteSourceFile, parseNoteSourceFile } from '../../utils/note-source'
import { splitTitleFromBlocks, blocksWithTitle } from '../../utils/note-title'
import type { NoteDetail } from '../../utils/shell'

// The note editor of one pane (moved from the note page; UI-5 redesigns it). Mounted once
// per note: the pane keys it by vault and id, so autosave never writes to another note.
const props = defineProps<{
  vault: string
  note: NoteDetail['note']
  startInSource?: boolean
}>()

const { t } = useI18n()
const { state } = useShell()

const noteId = ref(props.note.id)
const isNew = ref(false)
const title = ref(t('notePage.untitled'))
const frontmatter = ref<Record<string, unknown>>({})
const blocks = ref<BlockNode[]>([createEmptyBlock('paragraph')])
const editorMode = ref<EditorMode>('blocks')
const sourceText = ref('')
const sourceError = ref<string | null>(null)
const frontmatterOpen = ref(false)
const shortcutsOpen = ref(false)
const prompt = ref<{ request: (p: { kind: 'link' | 'wikilink', confirm: (value: string | null) => void }) => void } | null>(null)

const { data: vaultData } = useVaultNotes(props.vault)
const vaultNotes = computed(() =>
  (vaultData.value?.notes ?? []).map(note => ({ id: note.id, title: note.title })),
)

const parsed = parseMarkdownToDocument(props.note.content).blocks
const split = splitTitleFromBlocks(parsed.length > 0 ? parsed : [createEmptyBlock('paragraph')])
title.value = split.title || props.note.title
frontmatter.value = { ...props.note.frontmatter }
blocks.value = split.bodyBlocks.length > 0 ? split.bodyBlocks : [createEmptyBlock('paragraph')]
sourceText.value = buildNoteSourceFile(frontmatter.value, serializeDocument({
  blocks: blocksWithTitle(title.value, blocks.value),
}))

const { status, errorMessage, markClean, isClean } = useNoteAutosave({
  vault: props.vault,
  noteId,
  title,
  blocks,
  frontmatter,
  editorMode,
  sourceText,
  isNew,
  async onCreated(createdId) {
    await navigateTo(notePath(props.vault, createdId), { replace: true })
  },
})
markClean()

function switchToSource() {
  const wasClean = isClean()
  sourceError.value = null
  sourceText.value = buildNoteSourceFile(
    frontmatter.value,
    serializeDocument({ blocks: blocksWithTitle(title.value, blocks.value) }),
  )
  editorMode.value = 'source'
  // Re-baseline after a lossless mode switch so round-trip noise does not save.
  if (wasClean) markClean()
}

function switchToBlocks() {
  const wasClean = isClean()
  const parsed = parseNoteSourceFile(sourceText.value)
  if (parsed.error) {
    sourceError.value = parsed.error
    return
  }
  sourceError.value = null
  frontmatter.value = { ...parsed.frontmatter }
  const document = parseMarkdownToDocument(parsed.content)
  const split = splitTitleFromBlocks(document.blocks.length > 0 ? document.blocks : [createEmptyBlock('paragraph')])
  title.value = split.title
  blocks.value = split.bodyBlocks.length > 0 ? split.bodyBlocks : [createEmptyBlock('paragraph')]
  editorMode.value = 'blocks'
  if (wasClean) markClean()
}

if (props.startInSource) switchToSource()
// "Show Markdown" from a note menu; "Toggle Markdown / Rendered" (palette, ⌘⇧M) goes both ways.
watch(() => state.value.markdown, (request) => {
  if (request?.vault !== props.vault || request.id !== noteId.value) return
  if (editorMode.value === 'blocks') switchToSource()
  else if (request.toggle) switchToBlocks()
})

onBeforeUnmount(() => {
  blocks.value = stripTrailingEmptyBlocks(blocks.value)
})
</script>

<template>
  <div>
    <div class="mb-6 flex flex-wrap items-center justify-end gap-2">
      <FluffmindIconButton
        :label="t('notePage.shortcuts')"
        :aria-expanded="shortcutsOpen"
        @click="shortcutsOpen = !shortcutsOpen"
      >
        <span class="i-lucide-keyboard" aria-hidden="true" />
      </FluffmindIconButton>
      <FluffmindButton
        variant="secondary"
        size="sm"
        @click="frontmatterOpen = true"
      >
        {{ t('notePage.properties') }}
      </FluffmindButton>
      <FluffmindButton
        variant="secondary"
        size="sm"
        @click="editorMode === 'blocks' ? switchToSource() : switchToBlocks()"
      >
        {{ editorMode === 'blocks' ? t('notePage.markdown') : t('notePage.blocks') }}
      </FluffmindButton>
      <span class="md3-label-md">
        <template v-if="status === 'saving'">{{ t('notePage.saving') }}</template>
        <template v-else-if="status === 'saved'">{{ t('notePage.saved') }}</template>
        <template v-else-if="status === 'error'">{{ t('notePage.saveError') }}</template>
      </span>
    </div>

    <div
      v-if="shortcutsOpen"
      class="md3-card mb-4 p-3 md3-body-sm text-on-surface-variant"
    >
      <p><strong>{{ t('notePage.keyDel') }}</strong> — {{ t('notePage.keyDelHelp') }}</p>
      <p><strong>{{ t('notePage.keyDelete') }}</strong> — {{ t('notePage.keyDeleteHelp') }}</p>
      <p><strong>{{ t('notePage.keyEnter') }}</strong> — {{ t('notePage.keyEnterHelp') }}</p>
    </div>

    <NoteTitleField v-model="title" />

    <BlockEditor
      v-if="editorMode === 'blocks'"
      v-model="blocks"
      :vault-notes="vaultNotes"
      :autofocus="false"
      @inline-prompt="prompt?.request($event)"
    />

    <div v-else class="flex flex-col gap-2">
      <textarea
        v-model="sourceText"
        rows="24"
        class="md3-field min-h-[60vh] resize-y font-mono md3-body-md"
        :aria-label="t('shell.markdownSource', { title })"
        spellcheck="false"
      />
      <p v-if="sourceError" class="text-sm text-error">
        {{ sourceError }}
      </p>
    </div>

    <p v-if="errorMessage" class="mt-4 text-sm text-error">
      {{ errorMessage }}
    </p>

    <NoteFrontmatterPanel
      v-model:open="frontmatterOpen"
      v-model:frontmatter="frontmatter"
    />
    <ShellInlinePrompt ref="prompt" />
  </div>
</template>
