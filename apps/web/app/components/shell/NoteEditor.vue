<script setup lang="ts">
import {
  BlockEditor,
  blockPlainText,
  createEmptyBlock,
  parseMarkdownToDocument,
  provideEditorTranslate,
  stripTrailingEmptyBlocks,
} from '@fluffmind/editor-blocks'
import type { BlockNode, CodeHighlight, EditorFiles, PreviewLinks } from '@fluffmind/editor-blocks'
import { FluffmindConfirmDialog, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'
import { Document } from 'yaml'

import { useAttachments, useAttachTarget } from '../../composables/useAttachments'
import { useLeaveGuard } from '../../composables/useLeaveGuard'
import {
  ATTACHMENT_ACCEPT,
  attachmentLink,
  isImageAttachment,
  isPdfAttachment,
  relativeLink,
  resolveAttachment,
  uploadError,
  uploadName,
  uploadPath,
  uploadPrecheck,
} from '../../utils/attachments'
import { useNoteAutosave } from '../../composables/useNoteAutosave'
import { usePalette } from '../../composables/usePalette'
import { fromTemplate } from '../../utils/daily-note'
import { hasHistory } from '../../utils/history'
import type { EditorMode } from '../../utils/note-autosave'
import { noteSourceText, parseNoteSourceFile, splitNoteSource, type WrittenFrontmatter } from '../../utils/note-source'
import { parentFolder } from '../../utils/palette'
import { showsGit } from '../../utils/platform'
import {
  documentMarkdown,
  frontmatterTitle,
  headingToBody,
  noteDisplayTitle,
  pageTitle,
  takeTitleHeading,
  titleInFrontmatter,
  type TitleHeading,
  type WrittenTitle,
} from '../../utils/note-title'
import { refusedMessage } from '../../utils/remotes'
import { otherPaneInVault, resolveWikilink, tagColor, type NoteDetail } from '../../utils/shell'
import { expandTemplate, mergeFrontmatter, undoMerge, withoutTitleHeading } from '../../utils/templates'
import { rightsIn } from '../../utils/tree-menu'
import { tooLargeForTrash } from '../../utils/trash'

// The note page (PRD-044 UI-5, wireframes 1–2): icon, title, properties, the live-preview
// block editor (ADR-008), or the whole file in Markdown mode. Mounted once per note: the
// pane keys it by vault and id, so autosave never writes to another note.
const props = defineProps<{
  vault: string
  note: NoteDetail['note']
  pane: 0 | 1
  readOnly: boolean
}>()

const { t, locale } = useI18n()
provideEditorTranslate((key, params) => t(`editor.${key}`, params ?? {}))

const mode = useViewMode(() => props.vault)
const saveState = useSaveState()

const noteId = ref(props.note.id)
const isNew = ref(false)
/** The first-line `# ` heading, out of the body while editing, and the header's text for it. */
const heading = ref<TitleHeading | null>(null)
const headingText = ref('')
const frontmatter = ref<Record<string, unknown>>({ ...props.note.frontmatter })
// The note title rule (`utils/note-title.ts`): the header edits a frontmatter `title`, else
// the first-line heading. A loaded `title` shows as written (the binary's title), not as JSON.
const written = ref<WrittenTitle>({
  value: props.note.frontmatter.title,
  text: frontmatterTitle(props.note.frontmatter) === null ? null : props.note.title,
})
const titleFromFrontmatter = computed(() => titleInFrontmatter(frontmatter.value))
const title = computed({
  get: () => pageTitle(frontmatter.value, written.value, headingText.value),
  set: (value: string) => {
    if (titleFromFrontmatter.value) frontmatter.value = { ...frontmatter.value, title: value }
    else headingText.value = value
  },
})
const blocks = ref<BlockNode[]>([])
const editorMode = ref<EditorMode>('blocks')
const sourceText = ref('')
const sourceError = ref<string | null>(null)
// Markdown mode shows the frontmatter as written while the properties still read as it.
const writtenFrontmatter = ref<WrittenFrontmatter | null>(
  typeof props.note.frontmatterText === 'string' ? { text: props.note.frontmatterText, data: { ...props.note.frontmatter } } : null,
)
const prompt = ref<{ request: (p: { kind: 'link' | 'wikilink' | 'reference' | 'embed', confirm: (value: string | null) => void }) => void } | null>(null)
const editor = ref<InstanceType<typeof BlockEditor> | null>(null)
// `[[` in the source view: the same picker and link text as Blocks' `[[` (card markdown-source-wikilink-autocomplete).
function pickLink() {
  const picker = prompt.value
  return picker && new Promise<string | null>(confirm => picker.request({ kind: 'reference', confirm }))
}
const titleEl = ref<HTMLElement | null>(null)

const { data: vaultData } = useVaultNotes(props.vault)
const vaultNotes = computed(() =>
  (vaultData.value?.notes ?? []).map(note => ({ id: note.id, title: note.title })),
)
// Vault files in the note (PRD-046 § 6, ADR-026): image and PDF lines and links to files resolve
// against the vault's attachment list; a writer uploads (paste, drop, "Attach file", `/image`,
// `/media`) and deletes; `/embed` picks a vault file (any role that writes, remote vaults too).
const toast = useToast()
const { attachments, refresh: refreshFiles } = useAttachments(props.vault)

// Read the notes and files here, not in `resolve`: a list that arrives after the note re-renders it.
const preview = computed<PreviewLinks>(() => {
  const notes = vaultData.value?.notes ?? []
  const list = attachments.value ?? []
  return {
    resolve: target => resolveWikilink(target, notes, noteId.value),
    noteHref: id => notePath(props.vault, id),
    tagHref: tag => tagPath(props.vault, tag),
    tagColor,
    attachment: (target, markdown) => {
      const found = resolveAttachment(noteId.value, target, !markdown, list)
      return 'path' in found ? { href: attachmentApi(props.vault, found.path), path: found.path } : null
    },
  }
})
const icon = computed(() => typeof frontmatter.value.icon === 'string' ? frontmatter.value.icon : '')

const deleting = ref<string | null>(null)
const { vaults, session } = useVaults()
/** A writer, on a local vault or a remote one that takes attachment writes (`tree-menu.ts` `vaultRights`). */
const canChangeFiles = computed(() => !props.readOnly && rightsIn(vaults.value, props.vault).files)

async function upload(file: File, pasted: boolean): Promise<string | null> {
  const name = uploadName(file.name, pasted)
  const refused = uploadPrecheck(file)
  if (refused) {
    toast.show(t(`editor.upload.${refused}`, { name }), 'error')
    return null
  }
  // The note the upload started in: the link is relative to it, even if it moves meanwhile.
  const note = noteId.value
  try {
    const { path } = await $fetch<{ path: string }>(vaultApi(props.vault, uploadPath(name, note)), {
      method: 'POST',
      body: file,
      headers: { 'Content-Type': 'application/octet-stream' },
    })
    void refreshFiles()
    return relativeLink(note, path)
  }
  catch (error) {
    toast.show(refusedMessage(error, t) ?? t(`editor.upload.${uploadError((error as { statusCode?: number }).statusCode)}`, { name }), 'error')
    return null
  }
}

/** Says where the file goes; a remote server without the version store keeps the plain wording. */
const deleteDescription = computed(() => {
  const vault = vaults.value.find(v => v.id === props.vault)
  const body = t(showsGit(session.value, vault) ? 'editor.file.deleteBody' : 'phone.editor.file.deleteBody', { path: deleting.value ?? '' })
  return hasHistory(vault) ? `${body} ${t('trash.goesTo')}` : body
})
/** A file the trash cannot keep (413): a second confirm offers "Delete permanently". */
const tooLarge = ref<string | null>(null)

async function deleteFile(path: string | null, permanent = false) {
  if (!path) return
  try {
    // `permanent` skips the trash (ADR-036 § 6); the default body is the plain JSON the guard wants.
    await $fetch(attachmentApi(props.vault, path), { method: 'DELETE', body: permanent ? { permanent: true } : {} })
    toast.show(t('editor.file.deleted', { path }))
  }
  catch (error) {
    if (!permanent && tooLargeForTrash(error)) {
      tooLarge.value = path
      return
    }
    toast.show(refusedMessage(error, t) ?? t('editor.file.deleteFailed'), 'error')
  }
  void refreshFiles()
}

const files = computed<EditorFiles>(() => {
  const list = attachments.value
  return {
    accept: ATTACHMENT_ACCEPT,
    resolve: (target, embed) => {
      if (!list) return null
      const found = resolveAttachment(noteId.value, target, embed, list)
      if ('ambiguous' in found) return { broken: 'ambiguous', count: found.ambiguous }
      if (!('path' in found)) return { broken: 'missing' }
      const src = attachmentApi(props.vault, found.path)
      const size = list.find(a => a.path === found.path)!.size
      if (isImageAttachment(found.path)) return { src, path: found.path, size }
      if (isPdfAttachment(found.path)) return { pdf: src, path: found.path, size }
      return { broken: 'file', open: src, path: found.path }
    },
    upload: canChangeFiles.value ? upload : undefined,
    remove: canChangeFiles.value ? (path) => { deleting.value = path } : undefined,
  }
})

// Fenced code blocks' colours: the highlighter chunk loads the first time a block asks (ADR-030 § 1).
const highlight: CodeHighlight = (code, lang) => import('../../utils/source-view/highlight').then(m => m.highlightLines(code, lang))

/** Shows `markdown`; a first-line heading becomes the header unless a `title` names the note. */
function setBody(blockList: BlockNode[], markdown: string) {
  const split = titleFromFrontmatter.value ? { heading: null, bodyBlocks: blockList } : takeTitleHeading(blockList, markdown)
  heading.value = split.heading
  headingText.value = split.heading?.text ?? ''
  blocks.value = split.bodyBlocks.length > 0 ? split.bodyBlocks : [createEmptyBlock('paragraph')]
}

function loadBody(markdown: string) {
  setBody(parseMarkdownToDocument(markdown).blocks, markdown)
}
loadBody(props.note.content)

// A `title` added or removed in the properties: the first-line heading goes back to the body
// as a normal block, or comes out of it, so the header always shows the note's title.
watch(titleFromFrontmatter, (fromFrontmatter) => {
  if (fromFrontmatter) {
    blocks.value = headingToBody(heading.value, headingText.value, blocks.value)
    heading.value = null
    headingText.value = ''
  }
  else if (!heading.value && !headingText.value) {
    setBody(blocks.value, documentMarkdown(null, '', blocks.value))
  }
}, { flush: 'sync' })

/** Shown in an empty header: the note's title without it (a heading left in the body, the file name). */
const titlePlaceholder = computed(() => title.value.trim()
  ? ''
  : noteDisplayTitle({ id: noteId.value, frontmatterTitle: null, content: documentMarkdown(heading.value, headingText.value, blocks.value) }))

// `/template` (PRD-049 § 6): the palette picks a template; its body goes to the editor (blocks
// under the line) and its frontmatter merges into the note's, both saved by the next autosave.
// The editor keeps no history: the toast's Undo removes the inserted blocks and the merged keys.
const palette = usePalette()
let mergedFrom: { before: Record<string, unknown>, after: Record<string, unknown> } | null = null

async function pickTemplate(): Promise<string | null> {
  const path = await new Promise<string | null>(resolve =>
    palette.open('template', { insert: true, onPick: resolve, onCancel: () => resolve(null) }))
  if (!path) return null
  let text: string
  try {
    text = (await $fetch<{ text: string }>(templatesApi(props.vault, path))).text
  }
  catch (error) {
    toast.show(refusedMessage(error, t) ?? t('palette.templates.failed'), 'error')
    return null
  }
  // Read before the merge: D13 may copy the template's title into a note that has none.
  const hadTitle = !!title.value.trim()
  const filled = expandTemplate(text, { title: title.value.trim() || titlePlaceholder.value,now: new Date(), locale: locale.value })
  const parsed = parseNoteSourceFile(fromTemplate(filled).content)
  if (parsed.error) {
    toast.show(t('editor.template.badFrontmatter', { name: path.slice(path.lastIndexOf('/') + 1) }), 'error')
    return null
  }
  const before = frontmatter.value
  const after = mergeFrontmatter(new Document(before), new Document(parsed.frontmatter)).toJS() as Record<string, unknown>
  frontmatter.value = after
  mergedFrom = { before, after }
  // D14: a note with a title does not take the template's title heading again.
  return hadTitle ? withoutTitleHeading(parsed.content) : parsed.content
}

function onTemplateInserted(ids: string[]) {
  const merged = mergedFrom
  mergedFrom = null
  const inserted = new Set(ids)
  toast.show(t('editor.template.inserted'), 'info', {
    label: t('editor.template.undo'),
    run: () => {
      const kept = blocks.value.filter(block => !inserted.has(block.id))
      blocks.value = kept.length ? kept : [createEmptyBlock('paragraph')]
      if (merged) frontmatter.value = undoMerge(frontmatter.value, merged.before, merged.after)
    },
  })
}

const { status, errorMessage, remote, dirty, markClean, isClean, flush, saveNow } = useNoteAutosave({
  vault: props.vault,
  noteId,
  title: headingText,
  heading,
  blocks,
  frontmatter,
  editorMode,
  sourceText,
  ...(writtenFrontmatter.value ? { writtenFrontmatter } : {}),
  isNew,
  contentHash: props.note.contentHash,
  async onCreated(createdId) {
    await navigateTo(notePath(props.vault, createdId), { replace: true })
  },
})
markClean()

// Edits not on disk (a refused save, a 409, a YAML error, the debounce) are lost by leaving:
// a pending save goes first, then only what is still unsaved asks.
const { leaving, settle } = useLeaveGuard({
  unsaved: () => !props.readOnly && (status.value === 'error' || dirty.value),
  flush,
  routes: props.pane === 0,
})

// The top bar shows the left pane's save state ("Saving…" from the first keystroke), the
// rail its headings.
if (props.pane === 0) {
  const outline = useNoteOutline()
  watchEffect(() => {
    saveState.value = {
      vault: props.vault,
      id: noteId.value,
      status: status.value === 'error' ? (remote.value?.reason === 'offline' ? 'offline' : 'error') : dirty.value || status.value === 'saving' ? 'saving' : 'saved',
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

  // "Attach file" opens this editor's picker while it shows blocks to a writer.
  const attach = useAttachTarget()
  const pick = () => editor.value?.pickFiles()
  watchEffect(() => {
    if (canChangeFiles.value && editorMode.value === 'blocks') attach.value = pick
    else if (attach.value === pick) attach.value = null
  })
  onBeforeUnmount(() => {
    if (attach.value === pick) attach.value = null
  })
}

function switchToSource() {
  const wasClean = isClean()
  sourceError.value = null
  sourceText.value = noteSourceText(
    frontmatter.value,
    documentMarkdown(heading.value, headingText.value, blocks.value),
    writtenFrontmatter.value,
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
  written.value = { value: parsed.frontmatter.title, text: frontmatterTitle(parsed.frontmatter, parsed.titleText) }
  frontmatter.value = { ...parsed.frontmatter }
  // Back to Markdown shows the text typed (saved or not) while no property changes.
  if (writtenFrontmatter.value)
    writtenFrontmatter.value = { text: splitNoteSource(sourceText.value).frontmatterText, data: { ...parsed.frontmatter } }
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
    && !otherPaneInVault(props.vault, props.pane, currentNote.value?.vault ?? null, shell.value.splitVault, shell.value.splitKind === 'note' ? shell.value.split : null)) {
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
    <ShellRemoteUnsaved v-if="remote" :failure="remote" @retry="saveNow" />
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
          :data-placeholder="titlePlaceholder"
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
        :files="files"
        :template="readOnly ? undefined : pickTemplate"
        :highlight="highlight"
        @inline-prompt="prompt?.request($event)"
        @template-inserted="onTemplateInserted"
      />
    </template>
    <template v-else>
      <ShellSourceEditor v-model="sourceText" :readonly="readOnly" :label="t('shell.markdownSource', { title })" :pick-link="readOnly ? undefined : pickLink" />
      <i18n-t keypath="notePage.source" tag="p" class="caption">
        <template #path>
          <code class="raw-code">{{ `${noteId}.md` }}</code>
        </template>
      </i18n-t>
      <p v-if="sourceError" class="save-error" role="alert">
        {{ sourceError }}
      </p>
    </template>

    <p v-if="errorMessage && !remote" class="save-error" role="alert">
      {{ t('notePage.saveError') }}: {{ errorMessage }}
    </p>
    <ShellInlinePrompt
      ref="prompt"
      :file-link="path => attachmentLink(noteId, path, attachments ?? [])"
      :embed="{ near: parentFolder(noteId), path: path => relativeLink(noteId, path) }"
    />
    <FluffmindConfirmDialog
      v-model:open="leaving"
      :title="t('note.leaveTitle')"
      :description="t('note.leaveBody')"
      :confirm-label="t('note.leave')"
      :cancel-label="t('note.stay')"
      :close-label="t('common.close')"
      danger
      @confirm="settle(true)"
    />
    <FluffmindConfirmDialog
      :open="deleting !== null"
      :title="t('editor.file.deleteTitle')"
      :description="deleteDescription"
      :confirm-label="t('editor.file.deleteConfirm')"
      :cancel-label="t('dialog.cancel')"
      :close-label="t('common.close')"
      danger
      @update:open="!$event && (deleting = null)"
      @confirm="deleteFile(deleting)"
    />
    <FluffmindConfirmDialog
      :open="tooLarge !== null"
      :title="t('trash.permanentTitle')"
      :description="t('trash.permanentBody', { path: tooLarge ?? '' })"
      :confirm-label="t('trash.permanentConfirm')"
      :cancel-label="t('dialog.cancel')"
      :close-label="t('common.close')"
      danger
      @update:open="!$event && (tooLarge = null)"
      @confirm="deleteFile(tooLarge, true)"
    />
  </article>
</template>
