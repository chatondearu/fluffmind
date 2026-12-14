<script setup lang="ts">
import { FluffmindButton, useToast } from '@fluffmind/design-system/src/components'
import { attachmentLinkTarget } from '@fluffmind/editor-blocks/src/files'
import { useI18n } from 'vue-i18n'

import { changedNotes, changedVaults, noteKey, openNote } from '../../composables/useOpenNotes'
import { fileOpen, resolveAttachment } from '../../utils/attachments'
import { resolveMarkdownNote, type MarkdownNote } from '../../utils/markdown-note'
import { remoteFailure } from '../../utils/remotes'
import { isBoard, resolveWikilink, type NoteDetail, wikilinkHasPath, wikilinkNote } from '../../utils/shell'
import { openSourceLink, type LinkOpen } from '../../utils/source-view/matchers'

// One pane of the note view: a region named after the note, its header, then the note
// editor, the board (a Kanban note) or the missing-note empty state, in the page container.
const props = defineProps<{ vault: string, id: string, pane: 0 | 1 }>()

const { t } = useI18n()
const toast = useToast()
const { noteShown, closeSplit, openSplit, go, createNote, itemMoved } = useShell()
const { readOnly } = useVaults()
const { data: vaultData } = useVaultNotes(() => props.vault)

// Component state, not useFetch: a pane lives for one note, and a useFetch key whose
// components had all unmounted came back empty when the note was opened again.
const data = ref<NoteDetail | null>(null)
const error = ref<unknown>(null)
async function refresh() {
  try {
    data.value = await $fetch<NoteDetail>(noteApi(props.vault, props.id))
    error.value = null
  }
  catch (e) {
    error.value = e
  }
}
void refresh()

// Written elsewhere (another window, a move's link rewrite, an agent: ADR-028 § 7): a clean
// editor shows the new text; one holding edits keeps them (its save then gets the 409).
// Deleted elsewhere: a clean pane goes as a delete made here does (tab and pane closed); one
// holding edits stays, its text there to copy, and its save says the note is gone.
const editorKey = ref(0)
watch(() => [changedNotes[noteKey(props.vault, props.id)], changedVaults[props.vault]], async () => {
  const editor = openNote(props.vault, props.id)
  if (editor?.unsaved()) return
  let fresh: NoteDetail
  try {
    fresh = await $fetch<NoteDetail>(noteApi(props.vault, props.id))
  }
  catch (e) {
    // Only a note this pane showed: a missing one waiting for "Create it" stays.
    if ((e as { statusCode?: number }).statusCode === 404 && data.value && !openNote(props.vault, props.id)?.unsaved())
      void itemMoved(props.vault, props.id, null, false)
    return
  }
  if (openNote(props.vault, props.id)?.unsaved()) return
  const known = editor ? editor.hash() : data.value?.note.contentHash
  if (known && known === fresh.note.contentHash) return
  data.value = fresh
  error.value = null
  editorKey.value++
})
// A remote vault's server that could not be reached is not a missing note (RS5).
const unavailable = computed(() => data.value ? null : remoteFailure(error.value))
const missing = computed(() => !!error.value && !data.value && !unavailable.value)
const title = computed(() => data.value ? data.value.note.title : (missing.value ? t('shell.missing.title') : props.id.split('/').pop()!))
const folders = computed(() => props.id.split('/').slice(0, -1))
const crumb = computed(() => missing.value ? props.id.split('/').pop()! : title.value)
const board = computed(() => !!data.value && isBoard(data.value.note))
// Markdown mode (per vault, UI-5): the source view fills the pane, whatever the note width
// setting (ADR-030 § 6); a board's page is wide in both modes.
const mode = useViewMode(() => props.vault)

if (props.pane === 0) {
  useViewTitle(title)
  watch(data, (d) => {
    if (d) noteShown(props.vault, props.id)
  }, { immediate: true })
}

async function create() {
  await createNote(props.vault, props.id)
  await refresh()
}

/**
 * Wikilinks open here, as the prototype's links do: in the right pane when clicked there
 * (or with Alt), in a new tab with ⌘/Ctrl; an unresolved one creates its note.
 */
function onClick(event: MouseEvent) {
  if (event.button !== 0) return
  // A vault file in the note (an image, a file chip, a PDF's Open, an inline file link; cards
  // media-6, inline-file-link-alt-click): `fileOpen`. A link's own href opens the raw file
  // (⌘/Ctrl, Shift: the browser's tab or window).
  const file = (event.target as HTMLElement).closest<HTMLElement>('[data-vault-file]')
  if (file) {
    const how = event.metaKey || event.ctrlKey || event.shiftKey ? 'tab' : event.altKey ? 'right' : 'here'
    if (how === 'tab' && file.closest('a[href]')) return
    event.preventDefault()
    openFile(file.dataset.vaultFile!, how)
    return
  }
  // A tag chip in the text or on a board card: the tag view, in the app.
  const tag = (event.target as HTMLElement).closest<HTMLAnchorElement>('.bt a[data-tag], .board a[data-tag]')
  if (tag) {
    event.preventDefault()
    void navigateTo(tagPath(props.vault, tag.dataset.tag ?? ''))
    return
  }
  const how = event.altKey ? 'right' : event.metaKey || event.ctrlKey ? 'tab' : 'here'
  const link = (event.target as HTMLElement).closest<HTMLAnchorElement>('a[data-wikilink]')
  // A link to a vault file (handled above, or its own href) never opens a note (ADR-026 § 2).
  if (link && !link.dataset.attachment) {
    event.preventDefault()
    openLink(link.dataset.target ?? '', how)
    return
  }
  // A relative Markdown link to a note (`[text](index.md)`, `[text](../plan.md)`). An external
  // URL keeps its own href (`target=_blank`). An attachment is the vault-file branch above.
  const anchor = (event.target as HTMLElement).closest<HTMLAnchorElement>('a[href]')
  if (!anchor || anchor.dataset.wikilink || anchor.dataset.attachment) return
  const note = resolveMarkdownNote(props.id, anchor.getAttribute('href') ?? '', noteIds())
  if (!note) return
  event.preventDefault()
  openMarkdown(note, how)
}

/** A middle-click on a vault file that is no link (an embedded image): the raw file in a new tab. */
function onAuxClick(event: MouseEvent) {
  if (event.button !== 1) return
  const file = (event.target as HTMLElement).closest<HTMLElement>('[data-vault-file]')
  if (!file || file.closest('a[href]')) return
  event.preventDefault()
  openFile(file.dataset.vaultFile!, 'tab')
}

function openFile(path: string, how: LinkOpen) {
  const to = fileOpen(how, props.pane)
  if (to === 'raw') window.open(attachmentApi(props.vault, path), '_blank', 'noopener,noreferrer')
  else if (to === 'right') void openSplit(props.vault, path, true)
  else void navigateTo(filePath(props.vault, path))
}

/** A wikilink target opens its note (right pane: always from pane 1); unresolved, a writer creates it. */
function openLink(target: string, how: LinkOpen) {
  const id = resolveWikilink(target, vaultData.value?.notes ?? [], props.id)
  if (!id) {
    // A path (`folder/note`, `./note`, `../note`) creates nothing: the click used to POST that
    // id, and a missing folder came back as the generic "That did not work".
    if (wikilinkHasPath(target)) {
      toast.show(t('notePage.linkNotFound', { path: wikilinkNote(target) }), 'error')
      return
    }
    // `[[n#Heading]]` to a missing note creates `n`; `[[#Heading]]` names no note.
    const name = wikilinkNote(target)
    if (name && !readOnly.value) void createNote(props.vault, name)
    return
  }
  showNote(id, how)
}

function noteIds(): string[] {
  return (vaultData.value?.notes ?? []).map(n => n.id)
}

/** A Markdown `.md` destination: the note, or a message when none matches. Never creates one. */
function openMarkdown(note: MarkdownNote, how: LinkOpen) {
  if (!note.id) {
    toast.show(t('notePage.linkNotFound', { path: note.path }), 'error')
    return
  }
  showNote(note.id, how)
}

function showNote(id: string, how: LinkOpen) {
  if (props.pane === 1 || how === 'right') return openSplit(props.vault, id)
  void go(props.vault, id, how === 'tab')
}

// The source view's links (card markdown-source-wikilink-click): a vault file opens as its
// Rendered link does (`fileOpen`; nothing when no file matches), anything else as a wikilink.
const { attachments } = useAttachments(() => props.vault)
provide(openSourceLink, (target, how, kind) => {
  if (kind === 'markdown') {
    const note = resolveMarkdownNote(props.id, target, noteIds())
    if (note) openMarkdown(note, how)
    return
  }
  if (!attachmentLinkTarget(target, false)) return openLink(target, how)
  const found = resolveAttachment(props.id, target, true, attachments.value ?? [])
  if ('path' in found) openFile(found.path, how)
})
</script>

<template>
  <section class="pane" :aria-label="title" :data-pane="pane" @click.capture="onClick" @auxclick.capture="onAuxClick">
    <ShellPaneHeader
      :folders="folders"
      :current="crumb"
      :read-only="readOnly && !missing"
      :closable="pane === 1"
      @close="closeSplit"
    />
    <ShellPage v-if="unavailable">
      <ShellRemoteUnavailable :failure="unavailable" @retry="refresh" />
    </ShellPage>
    <ShellPage v-else-if="missing">
      <div class="empty" data-testid="empty-state">
        <span class="i-lucide-file icon" aria-hidden="true" />
        <h2>{{ t('shell.missing.heading') }}</h2>
        <i18n-t keypath="shell.missing.body" tag="p">
          <template #path>
            <code>{{ `${id}.md` }}</code>
          </template>
        </i18n-t>
        <FluffmindButton v-if="!readOnly" size="lg" @click="create">
          {{ t('shell.missing.create') }}
        </FluffmindButton>
      </div>
    </ShellPage>
    <!-- The board shows its own Markdown mode: the whole file, as it is on disk. -->
    <ShellPage v-else-if="data && board" wide>
      <ShellNoteBoard :key="editorKey" :vault="vault" :note="data.note" :pane="pane" :read-only="readOnly" />
    </ShellPage>
    <ShellPage v-else-if="data" :wide="mode === 'markdown'">
      <ShellNoteEditor :key="editorKey" :vault="vault" :note="data.note" :pane="pane" :read-only="readOnly" />
    </ShellPage>
  </section>
</template>
