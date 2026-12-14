<script setup lang="ts">
import {
  FluffmindButton,
  FluffmindConfirmDialog,
  FluffmindIconButton,
  FluffmindMenu,
  FluffmindMenuItem,
  FluffmindMenuSeparator,
} from '@fluffmind/design-system/src/components'
import { parseInlineMarkdown, writeInlinesToDom } from '@fluffmind/editor-blocks'
import type { PreviewLinks } from '@fluffmind/editor-blocks'
import type { KanbanBoard } from '@fluffmind/kanban'
import { useMediaQuery } from '@vueuse/core'
import type { ComponentPublicInstance, Directive } from 'vue'
import { useI18n } from 'vue-i18n'

import { useBoardAutosave, type BoardFile } from '../../composables/useBoardAutosave'
import { cachedAttachments } from '../../composables/useAttachments'
import { useLeaveGuard } from '../../composables/useLeaveGuard'
import { attachmentLink } from '../../utils/attachments'
import { addCard, addColumn, boardBody, boardFromBody, deleteColumn, editCard, moveCard, moveColumn, renameColumn } from '../../utils/board'
import { noteSourceText, parseNoteSourceFile, splitNoteSource, writtenAfterSave, type WrittenFrontmatter } from '../../utils/note-source'
import { otherPaneInVault, resolveWikilink, tagColor, type NoteDetail } from '../../utils/shell'
import { onWindowClose } from '../../utils/window-close'

// A Kanban note (PRD-044 UI-7, prototype `boardHtml`): the board in the wide page container,
// or its whole file in Markdown mode (the top bar's Board | Markdown, per vault). Edits save
// themselves like a note's (useBoardAutosave). Card text is rendered as DOM text and chips
// (writeInlinesToDom), never as HTML.
const props = defineProps<{ vault: string, note: NoteDetail['note'], pane: 0 | 1, readOnly: boolean }>()

const { t } = useI18n()
const mobile = useMediaQuery('(max-width: 47.99rem)')
const mode = useViewMode(() => props.vault)
const saveState = useSaveState()

const body = ref(props.note.content)
const frontmatter = ref<Record<string, unknown>>({ ...props.note.frontmatter })
const board = shallowRef<KanbanBoard>(boardFromBody(body.value))
const markdown = ref(false)
const source = ref('')
const parsedSource = computed(() => markdown.value ? parseNoteSourceFile(source.value) : null)
// Markdown mode shows and saves the frontmatter as written (PRD-049 D17), as a note's does;
// a read without `frontmatterText` (an older remote server) keeps the properties path.
const typed = typeof props.note.frontmatterText === 'string'
const written = ref<WrittenFrontmatter | null>(typed ? { text: props.note.frontmatterText!, data: { ...props.note.frontmatter } } : null)

// What the file holds; nothing to save while the Markdown's YAML does not parse.
const file = computed<BoardFile | null>(() => {
  const parsed = parsedSource.value
  if (!parsed) {
    // The board edits the body only: the frontmatter goes back as written (a text typed in
    // Markdown mode and not saved yet included).
    const w = written.value
    const same = w && JSON.stringify(w.data) === JSON.stringify(frontmatter.value)
    return same ? { content: body.value, frontmatter: frontmatter.value, frontmatterText: w.text } : { content: body.value, frontmatter: frontmatter.value }
  }
  if (parsed.error) return null
  if (!typed) return { content: parsed.content, frontmatter: parsed.frontmatter }
  const split = splitNoteSource(source.value)
  return { content: split.content, frontmatter: parsed.frontmatter, frontmatterText: split.frontmatterText }
})
const { status, errorMessage, remote, dirty, markClean, flush, saveNow } = useBoardAutosave({
  vault: props.vault,
  id: props.note.id,
  file,
  contentHash: props.note.contentHash,
  onSaved(saved, text) {
    if (typed) written.value = writtenAfterSave(written.value, saved, text, markdown.value)
  },
})

if (props.pane === 0) {
  watchEffect(() => {
    saveState.value = {
      vault: props.vault,
      id: props.note.id,
      status: status.value === 'error' ? (remote.value?.reason === 'offline' ? 'offline' : 'error') : dirty.value || status.value === 'saving' ? 'saving' : 'saved',
    }
  })
  onBeforeUnmount(() => {
    if (saveState.value?.id === props.note.id) saveState.value = null
  })
}

function update(next: KanbanBoard) {
  if (next === board.value) return
  board.value = next
  body.value = boardBody(next)
}

function showMarkdown() {
  const clean = !dirty.value
  source.value = noteSourceText(frontmatter.value, body.value, written.value)
  sourceAtOpen.value = source.value
  markdown.value = true
  // The same file written another way (YAML style) is not an edit.
  if (clean) markClean()
}

// Leaving drops edits not on disk: Markdown whose YAML does not parse (nothing saves it, UI-7
// review), a refused save (a 409), a pending one. A pending save goes first, then only what
// is still unsaved asks. A route change asks in the app; closing the tab, the browser.
const sourceAtOpen = ref('')
const yamlUnsaved = computed(() => !!parsedSource.value?.error && source.value !== sourceAtOpen.value)
const { leaving, settle } = useLeaveGuard({
  unsaved: () => !props.readOnly && (yamlUnsaved.value || status.value === 'error' || dirty.value),
  flush,
  routes: props.pane === 0,
})
// The desktop window has no beforeunload (ADR-027): its close asks in the app (WindowCloseDialog).
onWindowClose({ unsaved: () => yamlUnsaved.value })

// `[[` in the Markdown mode: the note editor's picker and link text (card markdown-source-wikilink-autocomplete).
const prompt = ref<{ request: (p: { kind: 'reference', confirm: (value: string | null) => void }) => void } | null>(null)
function pickLink() {
  const picker = prompt.value
  return picker && new Promise<string | null>(confirm => picker.request({ kind: 'reference', confirm }))
}

/** Back to the board; a file whose YAML does not parse stays in Markdown, with the error. */
function showBoard(): boolean {
  const parsed = parseNoteSourceFile(source.value)
  if (parsed.error) return false
  frontmatter.value = parsed.frontmatter
  body.value = parsed.content
  board.value = boardFromBody(parsed.content)
  // The text typed (saved or not) stays the board's frontmatter, and Markdown mode's next view.
  if (written.value) written.value = { text: splitNoteSource(source.value).frontmatterText, data: { ...parsed.frontmatter } }
  markdown.value = false
  return true
}

const { state: shell, currentNote } = useShell()
watch(mode, (next) => {
  if (next === 'markdown' && !markdown.value) showMarkdown()
  else if (next === 'rendered' && markdown.value && !showBoard()
    && !otherPaneInVault(props.vault, props.pane, currentNote.value?.vault ?? null, shell.value.splitVault, shell.value.splitKind === 'note' ? shell.value.split : null)) {
    mode.value = 'markdown'
  }
}, { immediate: true })

// Card text: wikilinks, #tags as chips, code, bold, italic, as in a note; links and chips are
// opened by the pane (NotePane), not followed.
const { data: vaultData } = useVaultNotes(props.vault)
const preview = computed<PreviewLinks>(() => {
  const notes = vaultData.value?.notes ?? []
  return {
    resolve: target => resolveWikilink(target, notes, props.note.id),
    noteHref: id => notePath(props.vault, id),
    tagHref: tag => tagPath(props.vault, tag),
    tagColor,
  }
})
function renderText(el: Element | ComponentPublicInstance | null, text: string, links: PreviewLinks) {
  if (el instanceof HTMLElement) writeInlinesToDom(el, parseInlineMarkdown(text), links)
}

// One card text field at a time: an existing card (`card` set) or a new one at a column's end.
const editing = ref<{ col: number, card?: number, text: string } | null>(null)

function startEdit(col: number, card: number, event?: MouseEvent) {
  if (props.readOnly || (event?.target as HTMLElement | undefined)?.closest('a')) return
  editing.value = { col, card, text: board.value.columns[col]!.cards[card]!.text }
}

function startAdd(col: number) {
  editing.value = { col, text: '' }
}

function commitEdit() {
  const e = editing.value
  if (!e) return
  editing.value = null
  const text = e.text.trim()
  update(e.card === undefined ? addCard(board.value, e.col, text) : editCard(board.value, e.col, e.card, { text }))
}

function onEditKeydown(event: KeyboardEvent) {
  if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) {
    event.preventDefault()
    commitEdit()
  }
  else if (event.key === 'Escape') {
    editing.value = null
  }
}

// Focus the field and keep it above the on-screen keyboard (the layout shrinks by it).
const vEditField: Directive<HTMLTextAreaElement> = {
  mounted(el) {
    el.focus()
    const show = () => el.scrollIntoView({ block: 'nearest' })
    show()
    window.visualViewport?.addEventListener('resize', show)
    ;(el as HTMLTextAreaElement & { unkeep?: () => void }).unkeep = () => window.visualViewport?.removeEventListener('resize', show)
  },
  unmounted(el) {
    (el as HTMLTextAreaElement & { unkeep?: () => void }).unkeep?.()
  },
}

function onTitleBlur(col: number, event: FocusEvent) {
  const el = event.target as HTMLElement
  const next = renameColumn(board.value, col, el.textContent ?? '')
  // A refused title (blank) shows the column's title again.
  if (next === board.value) el.textContent = board.value.columns[col]!.title
  update(next)
}

function onTitleKeydown(col: number, event: KeyboardEvent) {
  const el = event.target as HTMLElement
  if (event.key === 'Escape') el.textContent = board.value.columns[col]!.title
  if (event.key === 'Enter' || event.key === 'Escape') {
    event.preventDefault()
    el.blur()
  }
}

// Drag and drop with the mouse; the card menu's "Move to column" is the keyboard way.
type Drag = { kind: 'card', col: number, card: number } | { kind: 'column', col: number }
const drag = ref<Drag | null>(null)

function onDragStart(payload: Drag, event: DragEvent) {
  drag.value = payload
  if (!event.dataTransfer) return
  event.dataTransfer.effectAllowed = 'move'
  event.dataTransfer.setData('text/plain', '')
  const item = (event.target as HTMLElement).closest<HTMLElement>(payload.kind === 'card' ? '.card' : '.col')
  if (item) event.dataTransfer.setDragImage(item, 0, 0)
}

function onDragOver(event: DragEvent) {
  if (!drag.value) return
  event.preventDefault()
  if (event.dataTransfer) event.dataTransfer.dropEffect = 'move'
}

/** A drop on a card goes before it; on the column, a card goes to its end. */
function onDrop(col: number, card: number | undefined, event: DragEvent) {
  const from = drag.value
  drag.value = null
  if (!from) return
  event.preventDefault()
  event.stopPropagation()
  if (from.kind === 'column') {
    const title = board.value.columns[from.col]!.title
    update(moveColumn(board.value, from.col, col))
    announce(t('board.movedColumn', { column: title }))
  }
  else {
    moveCardTo(from.col, from.card, col, card)
  }
}

// Moves are said out loud (the board changes where the eye is not); a card moved from its
// menu keeps the focus on its own `⋯` in the new column (UI-7 review).
const announced = ref('')
function announce(text: string) {
  announced.value = ''
  nextTick(() => {
    announced.value = text
  })
}
const boardEl = ref<HTMLElement | null>(null)
function moveCardTo(col: number, card: number, to: number, before?: number, refocus = false) {
  const next = moveCard(board.value, col, card, to, before)
  if (next === board.value) return
  update(next)
  announce(t('board.movedCard', { column: next.columns[to]!.title }))
  if (!refocus) return
  const at = before ?? next.columns[to]!.cards.length - 1
  // After the menu closed and handed the focus back to its (moved) trigger.
  nextTick(() => setTimeout(() => {
    boardEl.value?.querySelectorAll('.col')[to]?.querySelectorAll<HTMLElement>('.card')[at]
      ?.querySelector<HTMLElement>('.card-actions button')
      ?.focus()
  }))
}
</script>

<template>
  <article v-if="markdown" class="note" :data-pane="pane">
    <ShellRemoteUnsaved v-if="remote" :failure="remote" @retry="saveNow" />
    <ShellSourceEditor v-model="source" :readonly="readOnly" :label="t('shell.markdownSource', { title: note.title })" :pick-link="readOnly ? undefined : pickLink" />
    <ShellInlinePrompt ref="prompt" :file-link="path => attachmentLink(note.id, path, cachedAttachments(vault) ?? [])" />
    <i18n-t keypath="notePage.source" tag="p" class="caption">
      <template #path>
        <code class="raw-code">{{ `${note.id}.md` }}</code>
      </template>
    </i18n-t>
    <p v-if="parsedSource?.error" class="save-error" role="alert">
      {{ parsedSource.error }}
    </p>
    <p v-if="errorMessage && !remote" class="save-error" role="alert">
      {{ t('notePage.saveError') }}: {{ errorMessage }}
    </p>
    <FluffmindConfirmDialog
      v-model:open="leaving"
      :title="t('board.leaveTitle')"
      :description="yamlUnsaved ? t('board.leaveBody') : t('note.leaveBody')"
      :confirm-label="t('board.leave')"
      :cancel-label="t('board.stay')"
      :close-label="t('common.close')"
      danger
      @confirm="settle(true)"
    />
  </article>
  <template v-else>
    <div class="page-spacer" />
    <h1 class="page-title">
      {{ note.title }}
    </h1>
    <!-- The Board | Markdown switch is in the bottom bar on mobile (owner, 2026-12-07). -->
    <p class="caption board-caption">
      {{ mobile ? t('board.captionMobile') : t('board.caption') }}
    </p>
    <ShellRemoteUnsaved v-if="remote" :failure="remote" @retry="saveNow" />
    <p v-else-if="errorMessage" class="save-error" role="alert">
      {{ t('notePage.saveError') }}: {{ errorMessage }}
    </p>
    <p class="sr-only" aria-live="polite" aria-atomic="true">
      {{ announced }}
    </p>
    <div ref="boardEl" class="board" :class="{ dragging: !!drag }">
      <section
        v-for="(column, c) in board.columns"
        :key="c"
        class="col"
        :aria-label="column.title"
        @dragover="onDragOver"
        @drop="onDrop(c, undefined, $event)"
      >
        <h3 class="col-head">
          <span
            :key="column.title"
            class="col-title"
            :contenteditable="readOnly ? undefined : 'true'"
            :role="readOnly ? undefined : 'textbox'"
            :aria-label="readOnly ? undefined : t('board.columnTitle')"
            spellcheck="false"
            @blur="onTitleBlur(c, $event)"
            @keydown="onTitleKeydown(c, $event)"
          >{{ column.title }}</span>
          <span class="micro">{{ column.cards.length }}</span>
        </h3>
        <div v-if="!readOnly" class="item-actions col-actions">
          <span
            class="grip i-lucide-grip-vertical"
            role="img"
            draggable="true"
            :aria-label="t('board.dragColumn')"
            :title="t('board.dragColumn')"
            @dragstart="onDragStart({ kind: 'column', col: c }, $event)"
            @dragend="drag = null"
          />
          <FluffmindIconButton size="sm" :label="t('board.deleteColumn', { title: column.title })" @click="update(deleteColumn(board, c))">
            <span class="i-lucide-trash-2" aria-hidden="true" />
          </FluffmindIconButton>
        </div>

        <div
          v-for="(card, k) in column.cards"
          :key="`${c}:${k}`"
          class="card"
          data-testid="board-card"
          @dragover="onDragOver"
          @drop="onDrop(c, k, $event)"
        >
          <textarea
            v-if="editing && editing.col === c && editing.card === k"
            v-model="editing.text"
            v-edit-field
            class="card-field"
            rows="2"
            :aria-label="t('board.cardText')"
            @keydown="onEditKeydown"
            @blur="commitEdit"
          />
          <span
            v-else
            :ref="el => renderText(el, card.text, preview)"
            class="card-text"
            :class="{ done: card.checked }"
            @click="startEdit(c, k, $event)"
          />
          <div v-if="!readOnly" class="item-actions card-actions">
            <span
              class="grip i-lucide-grip-vertical"
              role="img"
              draggable="true"
              :aria-label="t('board.dragCard')"
              :title="t('board.dragCard')"
              @dragstart="onDragStart({ kind: 'card', col: c, card: k }, $event)"
              @dragend="drag = null"
            />
            <FluffmindMenu :label="t('board.cardActions')" align="end">
              <template #trigger>
                <FluffmindIconButton size="sm" :label="t('board.cardActions')">
                  <span class="i-lucide-ellipsis" aria-hidden="true" />
                </FluffmindIconButton>
              </template>
              <FluffmindMenuItem icon="i-lucide-pencil" @select="startEdit(c, k)">
                {{ t('board.editCard') }}
              </FluffmindMenuItem>
              <FluffmindMenuItem :icon="card.checked ? 'i-lucide-square' : 'i-lucide-square-check'" @select="update(editCard(board, c, k, { checked: !card.checked }))">
                {{ card.checked ? t('board.markNotDone') : t('board.markDone') }}
              </FluffmindMenuItem>
              <template v-if="board.columns.length > 1">
                <FluffmindMenuSeparator />
                <!-- The keyboard way to move a card (drag and drop is mouse only). -->
                <template v-for="(other, o) in board.columns" :key="o">
                  <FluffmindMenuItem v-if="o !== c" icon="i-lucide-arrow-right" @select="moveCardTo(c, k, o, undefined, true)">
                    {{ t('board.moveTo', { title: other.title }) }}
                  </FluffmindMenuItem>
                </template>
              </template>
              <FluffmindMenuSeparator />
              <FluffmindMenuItem icon="i-lucide-trash-2" danger @select="update(editCard(board, c, k, { text: '' }))">
                {{ t('board.deleteCard') }}
              </FluffmindMenuItem>
            </FluffmindMenu>
          </div>
        </div>

        <div v-if="editing && editing.col === c && editing.card === undefined" class="card">
          <textarea
            v-model="editing.text"
            v-edit-field
            class="card-field"
            rows="2"
            :aria-label="t('board.newCardText')"
            @keydown="onEditKeydown"
            @blur="commitEdit"
          />
        </div>
        <FluffmindButton v-else-if="!readOnly" variant="ghost" class="add-card" @click="startAdd(c)">
          <span class="i-lucide-plus" aria-hidden="true" />{{ t('board.addCard') }}
        </FluffmindButton>
      </section>
      <FluffmindButton v-if="!readOnly" variant="ghost" class="add-col" @click="update(addColumn(board, t('board.newColumn')))">
        <span class="i-lucide-plus" aria-hidden="true" />{{ t('board.addColumn') }}
      </FluffmindButton>
    </div>
  </template>
</template>
