<script setup lang="ts">
import { isKanbanBoard } from '@fluffmind/kanban'
import {
  BlockEditor,
  createEmptyBlock,
  parseMarkdownToDocument,
  serializeDocument,
  stripTrailingEmptyBlocks,
} from '@fluffmind/editor-blocks'
import type { BlockNode } from '@fluffmind/editor-blocks'
import {
  FluffmindButton,
  FluffmindDialog,
  FluffmindIconButton,
  FluffmindTextField,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import type { NoteSummary, ResolvedLink } from '../../../../../server/vault/index'

import { useNoteAutosave, type EditorMode } from '../../../../composables/useNoteAutosave'
import { buildNoteSourceFile, parseNoteSourceFile } from '../../../../utils/note-source'
import { splitTitleFromBlocks, blocksWithTitle } from '../../../../utils/note-title'

// Remount the page on note→note navigation. Without this, `<NuxtPage>` reuses the
// instance: `useFetch` refetches but the `initialized` guard and `noteId` ref keep the
// previous note's state, so autosave would write to the wrong note. See review §blocker-3.
definePageMeta({
  key: route => route.path,
})

interface NoteDetailResponse {
  note: { id: string, title: string, frontmatter: Record<string, unknown>, content: string }
  links: ResolvedLink[]
  backlinks: NoteSummary[]
}

const { t } = useI18n()
const route = useRoute()
const vault = computed(() => String(route.params.vault))
rememberVaultId(vault.value)
const id = computed(() => {
  const slug = route.params.slug
  return Array.isArray(slug) ? slug.join('/') : String(slug)
})

const { data, error } = await useFetch<NoteDetailResponse>(() => `/api/notes/${id.value}`)

watch(
  data,
  (value) => {
    if (value?.note.frontmatter && isKanbanBoard(value.note.frontmatter)) {
      navigateTo(`/boards/${id.value}`, { replace: true })
    }
  },
  { immediate: true },
)

const noteId = ref(id.value)
const isNew = ref(false)
const title = ref(t('notePage.untitled'))
const frontmatter = ref<Record<string, unknown>>({})
const blocks = ref<BlockNode[]>([createEmptyBlock('paragraph')])
const editorMode = ref<EditorMode>('blocks')
const sourceText = ref('')
const sourceError = ref<string | null>(null)
const frontmatterOpen = ref(false)
const shortcutsOpen = ref(false)
const initialized = ref(false)
const inlinePromptOpen = ref(false)
const inlinePromptKind = ref<'link' | 'wikilink'>('link')
const inlinePromptValue = ref('')
let inlinePromptConfirm: ((value: string | null) => void) | null = null

const inlinePromptTitle = computed(() =>
  inlinePromptKind.value === 'link' ? t('notePage.linkUrl') : t('notePage.wikilinkTarget'),
)
const inlinePromptPlaceholder = computed(() =>
  inlinePromptKind.value === 'link' ? t('notePage.linkUrlPlaceholder') : t('notePage.wikilinkTargetPlaceholder'),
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

const { data: vaultData } = await useFetch<{ notes: NoteSummary[] }>('/api/notes')
const vaultNotes = computed(() =>
  (vaultData.value?.notes ?? []).map(note => ({ id: note.id, title: note.title })),
)

watch(
  data,
  (value) => {
    if (!value || initialized.value) return
    const parsed = parseMarkdownToDocument(value.note.content).blocks
    const split = splitTitleFromBlocks(parsed.length > 0 ? parsed : [createEmptyBlock('paragraph')])
    title.value = split.title || value.note.title
    frontmatter.value = { ...value.note.frontmatter }
    blocks.value = split.bodyBlocks.length > 0 ? split.bodyBlocks : [createEmptyBlock('paragraph')]
    sourceText.value = buildNoteSourceFile(frontmatter.value, serializeDocument({
      blocks: blocksWithTitle(title.value, blocks.value),
    }))
    initialized.value = true
  },
  { immediate: true },
)

const { status, errorMessage, markClean, isClean } = useNoteAutosave({
  noteId,
  title,
  blocks,
  frontmatter,
  editorMode,
  sourceText,
  isNew,
  async onCreated(createdId) {
    await navigateTo(notePath(vault.value, createdId), { replace: true })
  },
})

watch(
  initialized,
  (ready) => {
    if (ready) markClean()
  },
  { immediate: true },
)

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

onBeforeUnmount(() => {
  blocks.value = stripTrailingEmptyBlocks(blocks.value)
})
</script>

<template>
  <main class="md3-page max-w-3xl">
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

    <div v-if="error" class="text-error">
      {{ t('notePage.notFound') }}
    </div>

    <template v-else-if="data">
      <NoteTitleField v-model="title" />

      <BlockEditor
        v-if="editorMode === 'blocks'"
        v-model="blocks"
        :vault-notes="vaultNotes"
        @inline-prompt="onInlinePrompt"
      />

      <div v-else class="flex flex-col gap-2">
        <textarea
          v-model="sourceText"
          rows="24"
          class="md3-field min-h-[60vh] resize-y font-mono md3-body-md"
          spellcheck="false"
        />
        <p v-if="sourceError" class="text-sm text-error">
          {{ sourceError }}
        </p>
      </div>

      <p v-if="errorMessage" class="mt-4 text-sm text-error">
        {{ errorMessage }}
      </p>

      <section v-if="data.backlinks.length" class="mt-10 border-t border-outline-variant pt-6">
        <h2 class="mb-3 md3-label-lg">
          {{ t('notePage.backlinks') }}
        </h2>
        <ul class="flex flex-col gap-1">
          <li v-for="backlink in data.backlinks" :key="backlink.id">
            <NuxtLink :to="notePath(vault, backlink.id)" class="md3-body-md text-link hover:underline">
              {{ backlink.title }}
            </NuxtLink>
          </li>
        </ul>
      </section>
    </template>

    <NoteFrontmatterPanel
      v-model:open="frontmatterOpen"
      v-model:frontmatter="frontmatter"
    />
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
  </main>
</template>
