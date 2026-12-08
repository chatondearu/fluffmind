<script setup lang="ts">
import {
  BlockEditor,
  blockPlainText,
  createEmptyBlock,
  parseMarkdownToDocument,
  provideEditorTranslate,
  serializeDocument,
  stripTrailingEmptyBlocks,
} from '@fluffmind/editor-blocks'
import type { BlockNode, PreviewLinks } from '@fluffmind/editor-blocks'
import { useI18n } from 'vue-i18n'

import { useNoteAutosave } from '../../composables/useNoteAutosave'
import type { EditorMode } from '../../utils/note-autosave'
import { buildNoteSourceFile, parseNoteSourceFile } from '../../utils/note-source'
import { blocksWithTitle, frontmatterTitle, noteFileName, splitTitleFromBlocks } from '../../utils/note-title'
import { otherPaneInVault, resolveWikilink, tagColor, type NoteDetail } from '../../utils/shell'

// The note page (PRD-044 UI-5, wireframes 1–2): icon, title, properties, the live-preview
// block editor (ADR-008), or the whole file in Markdown mode. Mounted once per note: the
// pane keys it by vault and id, so autosave never writes to another note.
const props = defineProps<{
  vault: string
  note: NoteDetail['note']
  pane: 0 | 1
  readOnly: boolean
}>()

const { t } = useI18n()
provideEditorTranslate((key, params) => t(`editor.${key}`, params ?? {}))

const mode = useViewMode(() => props.vault)
const saveState = useSaveState()

const noteId = ref(props.note.id)
const isNew = ref(false)
/** The first-line `# ` heading, out of the body while editing. */
const heading = ref('')
const frontmatter = ref<Record<string, unknown>>({ ...props.note.frontmatter })
// The page title follows the note title rule: the frontmatter `title` when the note has one
// (edited there), else the first-line heading; the file name is the placeholder.
const titleInFrontmatter = computed(() => 'title' in frontmatter.value)
const title = computed({
  get: () => titleInFrontmatter.value ? frontmatterTitle(frontmatter.value) ?? '' : heading.value,
  set: (value: string) => {
    if (titleInFrontmatter.value) frontmatter.value = { ...frontmatter.value, title: value }
    else heading.value = value
  },
})
const blocks = ref<BlockNode[]>([])
const editorMode = ref<EditorMode>('blocks')
const sourceText = ref('')
const sourceError = ref<string | null>(null)
const prompt = ref<{ request: (p: { kind: 'link' | 'wikilink', confirm: (value: string | null) => void }) => void } | null>(null)
const editor = ref<InstanceType<typeof BlockEditor> | null>(null)
const titleEl = ref<HTMLElement | null>(null)

const { data: vaultData } = useVaultNotes(props.vault)
const vaultNotes = computed(() =>
  (vaultData.value?.notes ?? []).map(note => ({ id: note.id, title: note.title })),
)
// Read the notes here, not in `resolve`: a list that arrives after the note re-renders it.
const preview = computed<PreviewLinks>(() => {
  const notes = vaultData.value?.notes ?? []
  return {
    resolve: target => resolveWikilink(target, notes),
    noteHref: id => notePath(props.vault, id),
    tagHref: tag => tagPath(props.vault, tag),
    tagColor,
  }
})
const icon = computed(() => typeof frontmatter.value.icon === 'string' ? frontmatter.value.icon : '')

function loadBody(markdown: string) {
  const parsed = parseMarkdownToDocument(markdown).blocks
  const all = parsed.length > 0 ? parsed : [createEmptyBlock('paragraph')]
  // With a frontmatter title, a first-line heading is body text.
  const split = titleInFrontmatter.value ? { title: '', bodyBlocks: all } : splitTitleFromBlocks(all, markdown)
  heading.value = split.title
  blocks.value = split.bodyBlocks.length > 0 ? split.bodyBlocks : [createEmptyBlock('paragraph')]
}
loadBody(props.note.content)

const { status, errorMessage, dirty, markClean, isClean } = useNoteAutosave({
  vault: props.vault,
  noteId,
  title: heading,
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

// The top bar shows the left pane's save state ("Saving…" from the first keystroke), the
// rail its headings.
if (props.pane === 0) {
  const outline = useNoteOutline()
  watchEffect(() => {
    saveState.value = {
      vault: props.vault,
      id: noteId.value,
      status: status.value === 'error' ? 'error' : dirty.value || status.value === 'saving' ? 'saving' : 'saved',
    }
  })
  watchEffect(() => {
    const items = editorMode.value === 'blocks'
      ? blocks.value.filter(b => b.type === 'heading').map(b => ({ blockId: b.id, level: b.level ?? 1, text: blockPlainText(b) }))
      : []
    outline.value = { vault: props.vault, id: noteId.value, items }
  })
  onBeforeUnmount(() => {
    if (saveState.value?.id === noteId.value) saveState.value = null
    if (outline.value?.id === noteId.value) outline.value = null
  })
}

function switchToSource() {
  const wasClean = isClean()
  sourceError.value = null
  sourceText.value = buildNoteSourceFile(
    frontmatter.value,
    serializeDocument({ blocks: blocksWithTitle(heading.value, blocks.value) }),
  )
  editorMode.value = 'source'
  // Re-baseline after a lossless mode switch so round-trip noise does not save.
  if (wasClean) markClean()
}

/** Back to Rendered; a file whose YAML does not parse stays in Markdown, with the error. */
function switchToBlocks(): boolean {
  const wasClean = isClean()
  const parsed = parseNoteSourceFile(sourceText.value)
  if (parsed.error) {
    sourceError.value = parsed.error
    return false
  }
  sourceError.value = null
  frontmatter.value = { ...parsed.frontmatter }
  loadBody(parsed.content)
  editorMode.value = 'blocks'
  if (wasClean) markClean()
  return true
}

// A file whose YAML does not parse stays in Markdown. The vault's mode goes back to Markdown
// only when no other pane shows the vault: that pane keeps the mode it switched to.
const { state: shell, currentNote } = useShell()
watch(mode, (next) => {
  if (next === 'markdown' && editorMode.value === 'blocks') switchToSource()
  else if (next === 'rendered' && editorMode.value === 'source' && !switchToBlocks()
    && !otherPaneInVault(props.vault, props.pane, currentNote.value?.vault ?? null, shell.value.splitVault, shell.value.split)) {
    mode.value = 'markdown'
  }
}, { immediate: true })

// The title is a plain-text `h1`: written by hand, so a re-render never moves the caret.
function showTitle() {
  if (titleEl.value && document.activeElement !== titleEl.value) titleEl.value.textContent = title.value
}
watch(title, showTitle)
watch(titleEl, showTitle)

function onTitleInput() {
  title.value = (titleEl.value?.textContent ?? '').replace(/\n/g, ' ')
}

function onTitleKeydown(event: KeyboardEvent) {
  if (event.key !== 'Enter') return
  event.preventDefault()
  editor.value?.focusFirst()
}

function onTitlePaste(event: ClipboardEvent) {
  event.preventDefault()
  document.execCommand('insertText', false, (event.clipboardData?.getData('text/plain') ?? '').replace(/\s*\n\s*/g, ' '))
}

onBeforeUnmount(() => {
  blocks.value = stripTrailingEmptyBlocks(blocks.value)
})
</script>

<template>
  <article class="note" :data-pane="pane">
    <template v-if="editorMode === 'blocks'">
      <div v-if="icon" class="page-icon" aria-hidden="true" data-testid="page-icon">
        {{ icon }}
      </div>
      <div v-else class="page-spacer" />
      <!-- The heading stays a heading; the editable text inside it is a named textbox. -->
      <h1 class="page-title">
        <span
          ref="titleEl"
          class="page-title-text"
          :contenteditable="readOnly ? undefined : 'true'"
          :role="readOnly ? undefined : 'textbox'"
          :aria-label="readOnly ? undefined : t('notePage.titleLabel')"
          spellcheck="false"
          :data-placeholder="noteFileName(noteId)"
          @input="onTitleInput"
          @keydown="onTitleKeydown"
          @paste="onTitlePaste"
        />
      </h1>
      <ShellNoteProperties :id="noteId" v-model="frontmatter" :vault="vault" :read-only="readOnly" />
      <BlockEditor
        ref="editor"
        v-model="blocks"
        :vault-notes="vaultNotes"
        :autofocus="false"
        :readonly="readOnly"
        :preview="preview"
        @inline-prompt="prompt?.request($event)"
      />
    </template>
    <template v-else>
      <label class="sr-only" :for="`md-source-${pane}`">{{ t('shell.markdownSource', { title }) }}</label>
      <textarea
        :id="`md-source-${pane}`"
        v-model="sourceText"
        class="md-source"
        spellcheck="false"
        :readonly="readOnly"
      />
      <i18n-t keypath="notePage.source" tag="p" class="caption">
        <template #path>
          <code class="raw-code">{{ `${noteId}.md` }}</code>
        </template>
      </i18n-t>
      <p v-if="sourceError" class="save-error" role="alert">
        {{ sourceError }}
      </p>
    </template>

    <p v-if="errorMessage" class="save-error" role="alert">
      {{ t('notePage.saveError') }}: {{ errorMessage }}
    </p>
    <ShellInlinePrompt ref="prompt" />
  </article>
</template>
