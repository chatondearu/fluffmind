<script setup lang="ts">
import { FluffmindButton } from '@fluffmind/design-system/src/components'
import { computed, inject, nextTick, onMounted, onUnmounted, provide, ref, shallowRef, watch } from 'vue'

import { promoteBlockFromMarkdown, stripTrailingEmptyBlocks } from '../block-markdown'
import { reorderBlocksById } from '../reorder-blocks'
import {
  blockEditableText,
  createEmptyBlock,
  setBlockPlainText,
  splitTextAt,
} from '../block-text'
import { blockEditorContextKey, type BlockSurface } from '../block-editor-context'
import type { CodeHighlight } from '../code-highlight'
import { useEditorT } from '../editor-i18n'
import { toggleFileBlock } from '../embed'
import { deletableFile, type EditorFiles, IMAGE_ACCEPT, transferFiles, uploadIntoBlocks } from '../files'
import { createBlockId } from '../ids'
import { splitInlinesAt } from '../inline-marks'
import type { PreviewLinks } from '../inline-dom'
import { inlinesToMarkdown } from '../inlines'
import { createInlinePromptController, type InlinePromptKind } from '../inline-prompt'
import { parseMarkdownToDocument } from '../document'
import { blockKind, canConvert, convertBlock, isLineBlock, lineInlines, linePrefix, lineToBlock, splitLine } from '../line-block'
import { applyListShiftTab, applyListTab } from '../list-behavior'
import { isListBlock, listIndent, orderedListNumber } from '../list-utils'
import { registerDefaultBlocks } from '../register-defaults'
import { type BlockMenuCommand, blockMenuCommands, filterSlashCommands } from '../slash-commands'
import type { BlockNode } from '../types'
import BlockRenderer from './BlockRenderer.vue'
import SlashMenu, { type MenuOption } from './SlashMenu.vue'

registerDefaultBlocks()

const props = withDefaults(defineProps<{
  vaultNotes?: Array<{ id: string, title: string }>
  /** Focus the first block on mount (a new note). Off for an opened note: Tab starts at the skip link. */
  autofocus?: boolean
  /** A read-only vault: nothing is editable, no block handles, no "Add a block". */
  readonly?: boolean
  /** How rendered lines link wikilinks and tags (live preview). */
  preview?: PreviewLinks
  /** The vault's files: image targets, uploads (paste, drop, picker) and "Delete file". */
  files?: EditorFiles
  /** `/template` (PRD-049): the host picks a template and answers its body as Markdown, or null. */
  template?: () => Promise<string | null>
  /** Colours unfocused fenced code blocks (the app's highlighter); none: plain text. */
  highlight?: CodeHighlight
}>(), {
  vaultNotes: () => [],
  autofocus: true,
  readonly: false,
  preview: undefined,
  files: undefined,
  template: undefined,
  highlight: undefined,
})

const model = defineModel<BlockNode[]>({ required: true })
// A local copy, current at once: the model only shows a write once the parent re-renders, and
// a key handler reads its own write right away (the block to focus after Enter).
const blocks = shallowRef(model.value)
watch(model, (next) => {
  if (next !== blocks.value) blocks.value = next
})

const emit = defineEmits<{
  'inline-prompt': [payload: {
    kind: InlinePromptKind
    confirm: (value: string | null) => void
  }]
  /** Nested (a callout's blocks): ↑ on the first block, ↓ on the last. */
  'navigate': [direction: 'up' | 'down']
  /** Nested: Enter on an empty last line, which is removed. */
  'exit': []
  /** `/template`: the ids of the blocks its body became (the host's Undo removes them). */
  'template-inserted': [blockIds: string[]]
}>()

// An editor inside a block of another one (a callout's children) takes the outer editor's
// settings and prompts; its blocks are its own.
const parent = inject(blockEditorContextKey, null)
const nested = parent !== null
const isReadonly = computed(() => parent?.readonly.value ?? props.readonly)
const files = computed(() => parent ? parent.files.value : props.files)
const canUpload = computed(() => !isReadonly.value && !!files.value?.upload)

const t = useEditorT()
const listId = `fm-block-menu-${++menuCount}`
const surfaces = new Map<string, BlockSurface>()
const activeBlockId = ref<string | null>(null)
const dragFromBlockId = ref<string | null>(null)
const dragOverBlockId = ref<string | null>(null)
const suppressBlurPromotion = ref(false)

/** The open slash (`/`) or "Turn into" (handle, ⌘/) menu, for one block. */
const menu = ref<{ mode: 'slash' | 'block', blockId: string, query: string, sel: number, rect: DOMRect | null } | null>(null)

const inlinePrompt = createInlinePromptController((kind) => {
  emit('inline-prompt', {
    kind,
    confirm: (value: string | null) => inlinePrompt.confirm(value),
  })
})

/** Today as `YYYY-MM-DD`, local time (the slash menu's "Today's date"). */
function today(): string {
  const d = new Date()
  return [d.getFullYear(), d.getMonth() + 1, d.getDate()].map(n => String(n).padStart(2, '0')).join('-')
}

function deletablePath(block: BlockNode | undefined): string | undefined {
  return deletableFile(block, files.value, isReadonly.value)
}

const menuCommands = computed<BlockMenuCommand[]>(() => {
  const m = menu.value
  if (!m) return []
  // `/embed` picks a file through the host (`inline-prompt` kind `embed`), which a files host has.
  // `/template` only at the top level: a callout's blocks are not the note's (Undo, PRD-049).
  const list = filterSlashCommands(m.query, key => t(`slash.${key}`), m.mode, { upload: canUpload.value, embed: !!files.value, template: !nested && !isReadonly.value && !!props.template })
  if (m.mode !== 'block') return list
  const block = blocks.value[indexOf(m.blockId)]
  const fileLine = (block?.type === 'image' || block?.type === 'file') && !block.uploading && !isReadonly.value
  return blockMenuCommands(list, {
    edit: fileLine,
    // A callout with a list, code… cannot be turned into a text block without losing them; a
    // file line only turns into its embed or link (decision 5).
    convertible: !block || (block.type !== 'image' && canConvert(block)),
    deleteFile: !!deletablePath(block),
    toggle: fileLine && toggleFileBlock(block!) ? (block!.type === 'image' ? 'toLink' : 'toEmbed') : undefined,
  })
})

const menuOptions = computed<MenuOption[]>(() => menuCommands.value.map((command, i, all) => command === 'delete'
  ? { id: `${listId}-del`, label: t('menu.delete'), danger: true, separated: i > 0 && all[i - 1] !== 'deleteFile' }
  : command === 'deleteFile'
    ? { id: `${listId}-file`, label: t('menu.deleteFile'), danger: true, separated: i > 0 }
    : command === 'edit'
      ? { id: `${listId}-edit`, label: t('menu.edit') }
      : command === 'toEmbed' || command === 'toLink'
        ? { id: `${listId}-toggle`, label: t(`menu.${command}`), hint: command === 'toEmbed' ? '![]()' : '[]()', separated: all[i - 1] === 'edit' }
        : { id: `${listId}-${i}`, label: t(`slash.${command.key}`), hint: command.type === 'date' ? today() : command.hint, separated: all[i - 1] === 'edit' }))

/** "Edit" and "Delete…" are no "Turn into": a menu that starts with one is the block's actions. */
const blockMenuTitle = computed(() => typeof menuCommands.value[0] === 'string' ? t('menu.blockActions') : t('menu.turnInto'))

const isDragging = computed(() => dragFromBlockId.value !== null)

const visibleBlocks = computed(() => {
  const fromId = dragFromBlockId.value
  const overId = dragOverBlockId.value
  if (!fromId || !overId) return blocks.value
  return reorderBlocksById(blocks.value, fromId, overId)
})

// The prompt takes the focus: no blur promotion meanwhile, which would remount the block
// whose surface waits for the answer.
async function requestPrompt(kind: InlinePromptKind) {
  suppressBlurPromotion.value = true
  try {
    return await (parent ? parent.requestInlinePrompt(kind) : inlinePrompt.request(kind))
  }
  finally {
    suppressBlurPromotion.value = false
  }
}

provide(blockEditorContextKey, {
  blockIndex: computed(() => menu.value ? indexOf(menu.value.blockId) : null),
  blocks,
  requestInlinePrompt: requestPrompt,
  vaultNotes: computed(() => parent?.vaultNotes.value ?? props.vaultNotes),
  registerSurface(blockId, surface) {
    surfaces.set(blockId, surface)
  },
  unregisterSurface(blockId) {
    surfaces.delete(blockId)
  },
  readonly: isReadonly,
  preview: computed(() => parent ? parent.preview.value : props.preview),
  menu: computed(() => {
    const m = menu.value
    const option = menuOptions.value[m?.sel ?? 0]
    return m && option ? { blockId: m.blockId, listId, activeId: option.id } : null
  }),
  menuKeydown,
  openBlockMenu(blockId, anchor) {
    menu.value = { mode: 'block', blockId, query: '', sel: 0, rect: anchor }
  },
  files,
  highlight: computed(() => parent ? parent.highlight.value : props.highlight),
  insertFiles,
  toggleFile,
})

/** "Show as embed" / "Show as link", "Embed" / "Link": only the leading `!` of the line changes. */
function toggleFile(blockId: string) {
  const index = indexOf(blockId)
  const next = index === -1 || isReadonly.value ? null : toggleFileBlock(blocks.value[index]!)
  if (!next) return
  updateBlock(index, next)
  focusBlockById(blockId)
}

function indexOf(blockId: string): number {
  return blocks.value.findIndex(block => block.id === blockId)
}

function setBlocks(next: BlockNode[]) {
  blocks.value = next.length ? next : [createEmptyBlock('paragraph')]
  model.value = blocks.value
}

function updateBlock(index: number, next: BlockNode) {
  const copy = [...blocks.value]
  copy[index] = next
  setBlocks(copy)
}

function focusBlockById(blockId: string, offset?: number) {
  nextTick(() => surfaces.get(blockId)?.focus(offset))
}

function focusBlock(index: number, offset?: number) {
  const blockId = blocks.value[index]?.id
  if (blockId) focusBlockById(blockId, offset)
}

function insertBlockAfter(index: number, block: BlockNode) {
  const copy = [...blocks.value]
  copy.splice(index + 1, 0, block)
  setBlocks(copy)
  focusBlock(index + 1, 0)
}

/** Files to upload (PRD-046 § 6) into image lines after `afterBlockId` (`uploadIntoBlocks`). */
function insertFiles(afterBlockId: string | null, list: File[], pasted = false) {
  const upload = files.value?.upload
  if (!upload || isReadonly.value || !list.length) return
  void uploadIntoBlocks({ get: () => blocks.value, set: setBlocks }, afterBlockId, list, file => upload(file, pasted), createBlockId)
}

const picker = ref<HTMLInputElement | null>(null)
/** The block the picked files go after; the last focused one for the top bar's button. */
let pickAfter: string | null = null
let lastBlockId: string | null = null

/** "Attach file" and the slash menu's `/media` (any vault file type) and `/image` (`images`): the file picker. */
function pickFiles(afterBlockId: string | null = lastBlockId, images = false) {
  if (!canUpload.value || !picker.value) return
  pickAfter = afterBlockId
  picker.value.value = ''
  picker.value.accept = images ? IMAGE_ACCEPT : files.value?.accept ?? ''
  picker.value.click()
}

function onPicked() {
  insertFiles(pickAfter, Array.from(picker.value?.files ?? []))
}

/** The top-level block of this editor a drop landed on (nested editors' blocks are inside one). */
function dropBlockId(event: DragEvent): string | null {
  let el = (event.target as Element | null)?.closest?.('[data-block-id]') ?? null
  while (el && indexOf(el.getAttribute('data-block-id') ?? '') === -1) el = el.parentElement?.closest('[data-block-id]') ?? null
  return el?.getAttribute('data-block-id') ?? null
}

// Files dropped on the editor (a block drag is `isDragging`, handled by its block). Taken here,
// never by the browser (which would open the file), also when this editor cannot upload.
function onFilesDragOver(event: DragEvent) {
  if (nested || isDragging.value || !transferFiles(event.dataTransfer)) return
  event.preventDefault()
  event.dataTransfer!.dropEffect = canUpload.value ? 'copy' : 'none'
}

function onFilesDrop(event: DragEvent) {
  if (nested || isDragging.value) return
  const list = transferFiles(event.dataTransfer)
  if (!list) return
  event.preventDefault()
  insertFiles(dropBlockId(event), list)
}

/** On blur, a text line holding block Markdown (`---`, a fence, pasted lines) becomes those blocks. */
function promoteLater(blockId: string) {
  setTimeout(() => {
    const index = indexOf(blockId)
    const block = blocks.value[index]
    if (!block || suppressBlurPromotion.value || activeBlockId.value === blockId || isDragging.value) return
    const promoted = promoteBlockFromMarkdown(block)
    if (promoted.length === 1 && promoted[0] === block) return
    const copy = [...blocks.value]
    copy.splice(index, 1, ...promoted)
    setBlocks(copy)
  }, 0)
}

onMounted(() => {
  if (props.autofocus && !isReadonly.value) focusBlock(0, 0)
})

onUnmounted(() => {
  suppressBlurPromotion.value = true
  // Nested, the outer editor keeps the blocks (and an unchanged callout its source).
  if (!nested) model.value = stripTrailingEmptyBlocks(blocks.value)
  inlinePrompt.dispose()
})

/** Enter in a block that is not a live-preview line (callout body…): a text block after it. */
function handleEnter(index: number, offset: number) {
  closeMenu()
  const block = blocks.value[index]
  if (!block) return

  if (block.inlines?.length) {
    // Split by plain-text offset (matches getSelectionOffset), not markdown,
    // so marks aren't corrupted (C1).
    const { before, after } = splitInlinesAt(block.inlines, offset)
    updateBlock(index, { ...block, inlines: before })
    insertBlockAfter(index, { ...createEmptyBlock('paragraph'), inlines: after })
    return
  }

  const text = blockEditableText(block)
  const [before, after] = splitTextAt(text, offset)
  updateBlock(index, setBlockPlainText(block, before))
  insertBlockAfter(index, setBlockPlainText(createEmptyBlock('paragraph'), after))
}

function handleSplitLine(index: number, line: string, offset: number) {
  closeMenu()
  if (nested && !line && index > 0 && index === blocks.value.length - 1 && blocks.value[index]!.type === 'paragraph') {
    setBlocks(blocks.value.slice(0, index))
    emit('exit')
    return
  }
  const mutation = splitLine(blocks.value, index, line, offset)
  setBlocks(mutation.blocks)
  focusBlock(mutation.focusIndex, mutation.focusOffset)
}

function handleTab(index: number, event?: KeyboardEvent, outdent = false) {
  closeMenu()
  const mutation = outdent ? applyListShiftTab(blocks.value, index) : applyListTab(blocks.value, index)
  if (!mutation) return
  event?.preventDefault()
  setBlocks(mutation.blocks)
  focusBlock(mutation.focusIndex)
}

function handleShiftEnter(index: number, offset: number) {
  closeMenu()
  const block = blocks.value[index]
  if (!block) return

  if (block.inlines?.length) {
    const { before, after } = splitInlinesAt(block.inlines, offset)
    updateBlock(index, { ...block, inlines: [...before, { type: 'text', value: '\n' }, ...after] })
    focusBlock(index, offset + 1)
    return
  }

  const text = blockEditableText(block)
  const [before, after] = splitTextAt(text, offset)
  updateBlock(index, setBlockPlainText(block, `${before}\n${after}`))
  focusBlock(index, offset + 1)
}

/** Backspace in an empty block removes it; the caret goes to the end of the one above. */
function handleBackspaceEmpty(index: number) {
  closeMenu()
  if (index === 0 || blocks.value.length <= 1) return
  const copy = [...blocks.value]
  copy.splice(index, 1)
  setBlocks(copy)
  focusBlock(index - 1)
}

function deleteBlockAt(index: number) {
  const copy = [...blocks.value]
  copy.splice(index, 1)
  setBlocks(copy)
  focusBlock(Math.max(0, index - 1))
}

function handleDeleteBlock(index: number) {
  if (menu.value) return
  deleteBlockAt(index)
}

/** ↑ at the start of a block, ↓ at its end: the block above (caret at its end) or below (at its start). */
function handleNavigate(index: number, direction: 'up' | 'down') {
  closeMenu()
  if (direction === 'up' && index > 0) focusBlock(index - 1)
  else if (direction === 'down' && index < blocks.value.length - 1) focusBlock(index + 1, 0)
  else if (nested) emit('navigate', direction)
}

function handleFocus(blockId: string) {
  activeBlockId.value = blockId
  lastBlockId = blockId
}

function handleBlur(blockId: string) {
  if (menu.value?.blockId === blockId) closeMenu()
  if (activeBlockId.value === blockId) activeBlockId.value = null
  if (!isDragging.value) promoteLater(blockId)
}

function handleSlashChange(blockId: string, payload: { active: boolean, query: string, rect: DOMRect | null }) {
  if (payload.active) {
    const same = menu.value?.mode === 'slash' && menu.value.blockId === blockId && menu.value.query === payload.query
    menu.value = { mode: 'slash', blockId, query: payload.query, sel: same ? menu.value!.sel : 0, rect: payload.rect }
  }
  else if (menu.value?.mode === 'slash' && menu.value.blockId === blockId) {
    closeMenu()
  }
}

function closeMenu() {
  menu.value = null
}

/** The open menu's keys: ↑ ↓ move, ↵ picks, Esc closes; Tab closes it and moves on. */
function menuKeydown(event: KeyboardEvent): boolean {
  const m = menu.value
  const n = menuOptions.value.length
  if (!m || !n) return false
  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    event.preventDefault()
    m.sel = (m.sel + (event.key === 'ArrowDown' ? 1 : n - 1)) % n
    return true
  }
  if (event.key === 'Enter') {
    event.preventDefault()
    void pick(m.sel)
    return true
  }
  if (event.key === 'Escape') {
    event.preventDefault()
    closeMenu()
    return true
  }
  if (event.key === 'Tab') closeMenu()
  return false
}

/** A line block whose text is `markdown` (its prefix kept). */
function withText(block: BlockNode, markdown: string): BlockNode {
  return lineToBlock(linePrefix(block, orderedListNumber(blocks.value, indexOf(block.id))) + markdown, block)
}

async function pick(i: number) {
  const m = menu.value
  const command = menuCommands.value[i]
  const index = m ? indexOf(m.blockId) : -1
  const current = blocks.value[index]
  closeMenu()
  if (!m || !command || !current) return
  if (command === 'edit') return surfaces.get(m.blockId)?.edit?.()
  if (command === 'toEmbed' || command === 'toLink') return toggleFile(m.blockId)
  if (command === 'delete') return deleteBlockAt(index)
  if (command === 'deleteFile') {
    const path = deletablePath(current)
    if (path) files.value?.remove?.(path)
    return
  }
  // The slash menu: the `/query` typed in the line goes away.
  const text = isLineBlock(current) ? inlinesToMarkdown(lineInlines(current)) : ''
  const rest = m.mode === 'slash' ? text.replace(/^\/\S*\s?/, '') : text
  const base = isLineBlock(current) ? withText(current, rest) : current
  if (command.type === 'date') {
    updateBlock(index, withText(base, rest + today()))
  }
  else if (command.type === 'file') {
    updateBlock(index, base)
    pickFiles(base.id, command.images)
  }
  else if (command.type === 'embed') {
    // `/embed [x.pdf](attachments/x.pdf)`: that link, embedded.
    const link: BlockNode = { id: base.id, type: 'file', raw: rest.trim() }
    const embedded = rest.trim().startsWith('!') ? null : toggleFileBlock(link)
    if (embedded) {
      updateBlock(index, embedded)
      return focusBlockById(base.id)
    }
    updateBlock(index, base)
    const target = await requestPrompt('embed')
    const now = indexOf(base.id)
    if (!target || now === -1) return focusBlockById(base.id)
    // An empty line becomes the embed; a line with text keeps it, the embed goes below.
    const image: BlockNode = { id: rest.trim() ? createBlockId() : base.id, type: 'image', url: target, alt: '', title: '' }
    if (rest.trim()) return insertBlockAfter(now, image)
    updateBlock(now, image)
  }
  else if (command.type === 'template') {
    updateBlock(index, base)
    suppressBlurPromotion.value = true
    let markdown: string | null
    try {
      markdown = await props.template!()
    }
    finally {
      suppressBlurPromotion.value = false
    }
    if (markdown === null) return focusBlockById(base.id)
    const now = indexOf(base.id)
    const body = now === -1 ? [] : stripTrailingEmptyBlocks(parseMarkdownToDocument(markdown).blocks)
    if (!body.length) {
      // Frontmatter only: the host still offers its Undo.
      emit('template-inserted', [])
      return focusBlockById(base.id)
    }
    // The `/template` line, left empty, is replaced; a line with text stays, the body goes below.
    const copy = [...blocks.value]
    const empty = !rest.trim()
    copy.splice(empty ? now : now + 1, empty ? 1 : 0, ...body)
    setBlocks(copy)
    emit('template-inserted', body.map(block => block.id))
    return focusBlockById(body.at(-1)!.id)
  }
  else if (command.type === 'link') {
    updateBlock(index, base)
    const target = await requestPrompt('wikilink')
    const now = indexOf(base.id)
    if (target && now !== -1) updateBlock(now, withText(blocks.value[now]!, `${rest}[[${target}]]`))
  }
  else {
    updateBlock(index, convertBlock(base, command.type, command.level ?? 1))
  }
  focusBlockById(base.id)
}

/** "Add a block": a text block at the end, focused. */
function addBlock() {
  const block = createEmptyBlock('paragraph')
  setBlocks([...blocks.value, block])
  focusBlockById(block.id, 0)
}

/** The block handle: the "Turn into" menu, the caret in its block. */
function onHandle(block: BlockNode, event: MouseEvent) {
  const wrapper = (event.currentTarget as HTMLElement).parentElement
  surfaces.get(block.id)?.focus()
  nextTick(() => {
    menu.value = { mode: 'block', blockId: block.id, query: '', sel: 0, rect: (wrapper ?? (event.currentTarget as HTMLElement)).getBoundingClientRect() }
  })
}

function onBlockDragStart(blockId: string, event: DragEvent) {
  dragFromBlockId.value = blockId
  dragOverBlockId.value = blockId
  suppressBlurPromotion.value = true
  if (event.dataTransfer) {
    event.dataTransfer.effectAllowed = 'move'
    event.dataTransfer.setData('application/x-fluffmind-block-id', blockId)
    event.dataTransfer.setData('text/plain', blockId)
  }
}

function onBlockDragOver(blockId: string, event: DragEvent) {
  if (!isDragging.value) return
  event.preventDefault()
  dragOverBlockId.value = blockId
  if (event.dataTransfer) {
    event.dataTransfer.dropEffect = 'move'
  }
}

function onBlockDrop(targetBlockId: string, event: DragEvent) {
  if (!isDragging.value) return
  event.preventDefault()
  const fromId = dragFromBlockId.value
  dragFromBlockId.value = null
  dragOverBlockId.value = null
  suppressBlurPromotion.value = false
  if (!fromId || fromId === targetBlockId) return

  const next = reorderBlocksById(blocks.value, fromId, targetBlockId)
  setBlocks(next)
  focusBlockById(fromId, 0)
}

function onBlockDragEnd() {
  dragFromBlockId.value = null
  dragOverBlockId.value = null
  suppressBlurPromotion.value = false
}

function wrapperClass(block: BlockNode) {
  return [`b-${blockKind(block)}`, {
    'done': block.type === 'taskList' && block.checked,
    'is-dragged': isDragging.value && dragFromBlockId.value === block.id,
    'is-drop-target': isDragging.value && dragOverBlockId.value === block.id,
  }]
}

function numberOf(block: BlockNode): number | undefined {
  return block.type === 'orderedList' ? orderedListNumber(blocks.value, indexOf(block.id)) : undefined
}

defineExpose({
  confirmInlinePrompt(value: string | null) {
    inlinePrompt.confirm(value)
  },
  addBlock,
  /** The rail's outline: the caret goes to this block. */
  focusBlock: (blockId: string) => focusBlockById(blockId),
  /** The title's Enter: the first block. */
  focusFirst: () => focusBlock(0, 0),
  /** ↑ into a callout from below: its last block, the caret at the end. */
  focusLast: () => focusBlock(blocks.value.length - 1),
  /** The top bar's "Attach file": the picker; files go after the last focused block. */
  pickFiles: () => pickFiles(),
})
</script>

<script lang="ts">
let menuCount = 0
</script>

<template>
  <div
    class="blocks"
    :aria-label="nested ? undefined : t('content')"
    @dragover="onFilesDragOver"
    @drop="onFilesDrop"
  >
    <input
      v-if="canUpload"
      ref="picker"
      type="file"
      hidden
      multiple
      data-testid="file-picker"
      @change="onPicked"
    >
    <div
      v-for="block in visibleBlocks"
      :key="block.id"
      class="block"
      :class="wrapperClass(block)"
      :style="isListBlock(block) && listIndent(block) ? { paddingLeft: `${listIndent(block) * 1.5}rem` } : undefined"
      :data-testid="`block-${blockKind(block)}`"
      :data-n="numberOf(block)"
      :data-block-id="block.id"
      @dragover="onBlockDragOver(block.id, $event)"
      @drop="onBlockDrop(block.id, $event)"
    >
      <button
        v-if="!isReadonly"
        type="button"
        class="handle"
        tabindex="-1"
        draggable="true"
        :aria-label="t('menu.blockActions')"
        :aria-expanded="menu?.mode === 'block' && menu.blockId === block.id"
        @click="onHandle(block, $event)"
        @dragstart="onBlockDragStart(block.id, $event)"
        @dragend="onBlockDragEnd"
      >
        <span class="i-lucide-grip-vertical" aria-hidden="true" />
      </button>
      <BlockRenderer
        :block="block"
        :index="indexOf(block.id)"
        @update="updateBlock(indexOf(block.id), $event)"
        @enter="handleEnter(indexOf(block.id), $event)"
        @split-line="(line: string, offset: number) => handleSplitLine(indexOf(block.id), line, offset)"
        @shift-enter="handleShiftEnter(indexOf(block.id), $event)"
        @tab="handleTab(indexOf(block.id), $event)"
        @shift-tab="handleTab(indexOf(block.id), $event, true)"
        @backspace-empty="handleBackspaceEmpty(indexOf(block.id))"
        @delete-block="handleDeleteBlock(indexOf(block.id))"
        @navigate="handleNavigate(indexOf(block.id), $event)"
        @exit="insertBlockAfter(indexOf(block.id), createEmptyBlock('paragraph'))"
        @slash-change="handleSlashChange(block.id, $event)"
        @blur="handleBlur(block.id)"
        @focus="handleFocus(block.id)"
      />
    </div>
    <FluffmindButton v-if="!isReadonly && !nested" variant="ghost" class="add-block" @click="addBlock">
      <span class="i-lucide-plus add-block-icon" aria-hidden="true" />{{ t('addBlock') }}<kbd aria-hidden="true">/</kbd>
    </FluffmindButton>

    <SlashMenu
      v-if="menu && menuOptions.length"
      :id="listId"
      :label="menu.mode === 'block' ? blockMenuTitle : t('menu.insert')"
      :heading="menu.mode === 'block' ? blockMenuTitle : t('menu.blocks')"
      :options="menuOptions"
      :active="menu.sel"
      :anchor-rect="menu.rect"
      @select="pick"
    />
  </div>
</template>

<style>
/* Live-preview blocks (PRD-044 UI-5, the prototype's note page). Tokens only. */
.blocks { font-size: var(--fm-text-body); line-height: 1.55; color: var(--fm-charcoal); }
.block { position: relative; display: flex; align-items: flex-start; gap: 0.375rem; margin: 0.125rem 0; }
.block > :last-child { flex: 1; min-width: 0; }
.block.is-dragged { opacity: 0.4; }
.block.is-drop-target { box-shadow: 0 0 0 var(--fm-focus-width) var(--fm-primary-container); border-radius: var(--fm-radius-sm); }
.block > .handle {
  position: absolute;
  left: -1.875rem;
  top: 0.1875rem;
  display: inline-grid;
  place-items: center;
  width: 1.75rem;
  height: 1.75rem;
  padding: 0;
  border: 0;
  border-radius: var(--fm-radius-sm);
  background: transparent;
  color: var(--fm-slate);
  cursor: grab;
  opacity: 0;
}
.block > .handle:hover, .block > .handle[aria-expanded="true"] { background: var(--fm-surface-high); color: var(--fm-ink); }
.block:hover > .handle, .block:focus-within > .handle, .block > .handle[aria-expanded="true"] { opacity: 1; }
.bt {
  flex: 1;
  min-width: 0;
  min-height: 1.55em;
  padding: 0.1875rem 0.125rem;
  border-radius: var(--fm-radius-xs);
  outline: none;
  white-space: pre-wrap;
  word-break: break-word;
}
.bt.raw { font-family: var(--fm-font-mono); font-size: var(--fm-text-ui); color: var(--fm-ink); }
.bt:empty:focus::before, .bt:focus:has(> br:only-child)::before { content: attr(data-placeholder); color: var(--fm-placeholder); }
.b-h1 > .bt { margin-top: var(--fm-space-lg); font-size: var(--fm-text-h1); font-weight: 600; line-height: 1.25; color: var(--fm-ink); }
.b-h2 > .bt { margin-top: var(--fm-space-md); font-size: var(--fm-text-h2); font-weight: 600; line-height: 1.3; color: var(--fm-ink); }
.b-h3 > .bt, .b-h4 > .bt, .b-h5 > .bt, .b-h6 > .bt { margin-top: var(--fm-space-sm); font-size: var(--fm-text-h3); font-weight: 600; line-height: 1.4; color: var(--fm-ink); }
.b-ul::before, .b-ol::before { flex: none; width: 1.25rem; padding-top: 0.1875rem; text-align: right; color: var(--fm-charcoal); }
.b-ul::before { content: "•"; }
.b-ol::before { content: attr(data-n) "."; }
/* The browser's checkbox margins (the prototype keeps them), top aligned with the text. */
.b-task > input { width: 1rem; height: 1rem; margin: 0.4375rem 0.1875rem 0.1875rem 0.25rem; accent-color: var(--fm-primary); }
.b-task.done > .bt { color: var(--fm-slate); text-decoration: line-through; }
.b-quote > .bt { padding-left: 0.875rem; border-left: 0.1875rem solid var(--fm-charcoal); }
.b-hr [role="separator"] { height: 0.0625rem; margin: 0.875rem 0; background: var(--fm-hairline); outline-offset: 0.25rem; }
.bt code { padding: 0.0625rem 0.25rem; border-radius: var(--fm-radius-xs); background: var(--fm-surface); color: var(--fm-error); font-family: var(--fm-font-mono); font-size: 0.875em; }
.bt .wikilink { color: var(--fm-link); text-decoration: none; cursor: pointer; }
.bt .wikilink:hover { text-decoration: underline; }
.bt .wikilink.unresolved { color: var(--fm-slate); text-decoration: underline dashed; text-underline-offset: 0.1875rem; }
.bt .web-link { color: var(--fm-link); }
.bt .tag { vertical-align: baseline; cursor: pointer; }
/* DESIGN.md `image-block`: the image at rest; framed, with its fields, while focus is in it. */
.image-block { display: flex; flex-direction: column; gap: var(--fm-space-xs); border-radius: var(--fm-radius-md); outline: none; }
.image-block .image-fields { display: flex; flex-direction: column; gap: var(--fm-space-xs); }
.image-block:focus-within { outline: 0.0625rem solid var(--fm-hairline); outline-offset: var(--fm-space-xxs); }
.image-block:focus { outline: var(--fm-focus-width) solid var(--fm-primary); }
/* Attachments (ADR-026, DESIGN.md `upload-placeholder`, `broken-embed`). */
.upload-placeholder { display: flex; align-items: center; gap: var(--fm-space-xs); margin: 0; padding: 0.1875rem 0.125rem; font-size: var(--fm-text-caption); color: var(--fm-slate); }
.upload-placeholder .upload-icon { width: 1rem; height: 1rem; }
@media (prefers-reduced-motion: no-preference) {
  .upload-placeholder .upload-icon { animation: fm-spin 1s linear infinite; }
}
@keyframes fm-spin { to { transform: rotate(360deg); } }
.broken-embed {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--fm-space-xs);
  padding: var(--fm-space-sm);
  border: 0.0625rem dashed var(--fm-hairline);
  border-radius: var(--fm-radius-md);
  font-size: var(--fm-text-ui);
  color: var(--fm-slate);
}
.broken-embed .broken-icon { width: 1rem; height: 1rem; }
.broken-embed .broken-target { font-family: var(--fm-font-mono); overflow-wrap: anywhere; }
.broken-embed a { color: var(--fm-link); }
/* DESIGN.md `pdf-frame`, `attachment-card` (card A3). */
.pdf-frame { overflow: hidden; border: 0.0625rem solid var(--fm-hairline); border-radius: var(--fm-radius-md); }
.pdf-frame .file-bar { display: flex; align-items: center; gap: var(--fm-space-xs); padding: var(--fm-space-xxs) var(--fm-space-xs); border-bottom: 0.0625rem solid var(--fm-hairline); font-size: var(--fm-text-ui); }
.pdf-frame .file-icon { width: 1rem; height: 1rem; flex: none; color: var(--fm-slate); }
.pdf-frame .pdf-view { display: block; width: 100%; aspect-ratio: 4 / 3; max-height: 70vh; border: 0; }
.attachment-card { display: flex; align-items: center; gap: var(--fm-space-xs); padding: var(--fm-space-sm); border: 0.0625rem solid var(--fm-hairline); border-radius: var(--fm-radius-md); }
.attachment-card .card-icon { width: 1.25rem; height: 1.25rem; flex: none; color: var(--fm-slate); }
.attachment-card .file-name { display: flex; flex-direction: column; }
.attachment-card .card-name { font-size: var(--fm-text-ui); font-weight: 500; color: var(--fm-ink); }
.attachment-card .card-size { font-size: var(--fm-text-caption); color: var(--fm-slate); }
.pdf-frame .file-name, .attachment-card .file-name { flex: 1; min-width: 0; overflow-wrap: anywhere; }
/* DESIGN.md `attachment-chip` (ADR-029 § 6): a link to a vault file alone on its line. */
.file-block { padding: var(--fm-space-xxs) 0; border-radius: var(--fm-radius-md); outline: none; }
.file-block:focus { outline: var(--fm-focus-width) solid var(--fm-primary); outline-offset: var(--fm-space-xxs); }
.attachment-chip {
  display: inline-flex;
  align-items: center;
  gap: var(--fm-space-xs);
  max-width: 100%;
  padding: var(--fm-space-xs) var(--fm-space-sm);
  border: 0.0625rem solid var(--fm-hairline);
  border-radius: var(--fm-radius-md);
  color: var(--fm-charcoal);
  font-size: var(--fm-text-ui);
  line-height: var(--fm-line-ui);
  text-decoration: none;
}
a.attachment-chip:hover { background: var(--fm-surface); }
a.attachment-chip:focus-visible { outline: var(--fm-focus-width) solid var(--fm-primary); outline-offset: var(--fm-focus-width); }
.attachment-chip .chip-icon { width: 1rem; height: 1rem; flex: none; color: var(--fm-slate); }
.attachment-chip .chip-name { min-width: 0; font-weight: 500; overflow-wrap: anywhere; }
.attachment-chip .chip-dot, .attachment-chip .chip-size { flex: none; font-size: var(--fm-text-caption); color: var(--fm-slate); }
.attachment-chip.broken { border-style: dashed; color: var(--fm-slate); }
.file-block .file-fields { display: flex; flex-direction: column; gap: var(--fm-space-xs); margin-top: var(--fm-space-xs); }
/* DESIGN.md `block-more`: a file line's `⋯`, top right, on hover or focus (always on touch). */
.file-actions { position: relative; }
.file-actions .block-more { position: absolute; top: var(--fm-space-xxs); right: var(--fm-space-xxs); background: var(--fm-canvas); opacity: 0; }
.file-actions:hover .block-more, .file-actions:focus-within .block-more, .file-actions .block-more[aria-expanded="true"] { opacity: 1; }
.blocks > .add-block { margin-top: var(--fm-space-xs); padding: 0 var(--fm-space-xs); color: var(--fm-slate); }
.blocks > .add-block .add-block-icon { width: 1rem; height: 1rem; }
.block-menu {
  position: fixed;
  z-index: 50;
  min-width: 13.75rem;
  max-height: 20rem;
  overflow: auto;
  padding: var(--fm-space-xxs);
  border: 0.0625rem solid var(--fm-hairline);
  border-radius: var(--fm-radius-md);
  background: var(--fm-canvas);
  box-shadow: var(--fm-shadow-card);
  color: var(--fm-charcoal);
  font-family: var(--fm-font-sans);
  font-size: var(--fm-text-ui);
}
.block-menu-label { padding: 0.375rem var(--fm-space-xs) 0.125rem; font-size: var(--fm-text-micro); font-weight: 500; color: var(--fm-slate); }
.block-menu-item {
  display: flex;
  align-items: center;
  gap: var(--fm-space-xs);
  min-height: 2rem;
  padding: var(--fm-space-xxs) var(--fm-space-xs);
  border-radius: var(--fm-radius-sm);
  cursor: pointer;
}
.block-menu-item .grow { flex: 1; }
.block-menu-item:hover, .block-menu-item[aria-selected="true"] { background: var(--fm-surface-high); }
.block-menu-item.danger { color: var(--fm-error); }
.block-menu-item .desc { font-size: var(--fm-text-micro); color: var(--fm-slate); }
.block-menu-sep { height: 0.0625rem; margin: var(--fm-space-xxs) 0; background: var(--fm-hairline); }
@media (max-width: 47.99rem) {
  .block > .handle { display: none; }
  /* Touch targets ≥ 44px (DESIGN.md § Accessibility). */
  .attachment-chip { min-height: 2.75rem; }
  .file-actions .block-more { width: 2.75rem; height: 2.75rem; opacity: 1; }
}
</style>
