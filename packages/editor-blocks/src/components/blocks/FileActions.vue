<script setup lang="ts">
import {
  FluffmindContextMenu,
  FluffmindIconButton,
  FluffmindMenu,
  FluffmindMenuItem,
  FluffmindMenuSeparator,
} from '@fluffmind/design-system/src/components'
import { computed, inject } from 'vue'

import { blockEditorContextKey } from '../../block-editor-context'
import { useEditorT } from '../../editor-i18n'
import { type FileMenuItem, fileMenuItems } from '../../embed'
import { deletableFile, type FileView, fileHref } from '../../files'
import type { BlockNode } from '../../types'

// DESIGN.md `block-more` (PRD-048 § 12, decisions 3–4): an image, PDF or chip line's actions,
// from a right-click / long press / the context-menu key on the line (its slot) and from its `⋯`.
const props = defineProps<{
  block: BlockNode
  view: FileView | null
  /** The file's name, for the menu's name ("Actions for photo.png"). */
  name: string
  /** The line's root, focused again after an item (or Esc in the context menu). */
  focus: () => void
  /** "Edit": the block's form. */
  edit: () => void
}>()

const editor = inject(blockEditorContextKey, null)
const t = useEditorT()
const readonly = computed(() => editor?.readonly.value ?? true)
const href = computed(() => fileHref(props.view))
const deletePath = computed(() => deletableFile(props.block, editor?.files.value, readonly.value))
const items = computed(() => fileMenuItems(props.block, { readonly: readonly.value, open: !!href.value, deleteFile: !!deletePath.value }))
const label = computed(() => t('menu.fileActions', { name: props.name }))

const ICONS: Record<FileMenuItem, string> = {
  edit: 'i-lucide-pencil',
  showEmbed: 'i-lucide-image',
  showLink: 'i-lucide-link',
  open: 'i-lucide-external-link',
  deleteFile: 'i-lucide-trash-2',
}

/** What runs once the menu has closed and given the focus back (an item may move it). */
let after: (() => void) | null = null

function select(item: FileMenuItem) {
  const id = props.block.id
  const path = deletePath.value
  if (item === 'open') window.open(href.value, '_blank', 'noopener,noreferrer')
  after = item === 'edit'
    ? props.edit
    : item === 'showEmbed' || item === 'showLink'
      ? () => editor?.toggleFile(id)
      : item === 'deleteFile' && path
        // The host's confirm opens from the line, and gives the focus back to it.
        ? () => {
            props.focus()
            editor?.files.value?.remove?.(path)
          }
        : props.focus
}

/** `back`: where the focus goes when no item ran (the context menu: the line; `⋯`: itself). */
function closed(event: Event, back?: () => void) {
  const run = after ?? back
  after = null
  if (!run) return
  event.preventDefault()
  run()
}
</script>

<template>
  <div class="file-actions">
    <FluffmindContextMenu :label="label" :disabled="!items.length" @close-auto-focus="closed($event, focus)">
      <template #trigger>
        <slot />
      </template>
      <template v-for="(item, i) in items" :key="item">
        <FluffmindMenuSeparator v-if="item === 'deleteFile' && i > 0" />
        <FluffmindMenuItem :icon="ICONS[item]" :danger="item === 'deleteFile'" @select="select(item)">
          {{ t(`menu.${item}`) }}
        </FluffmindMenuItem>
      </template>
    </FluffmindContextMenu>
    <FluffmindMenu v-if="items.length" :label="label" align="end" @close-auto-focus="closed($event)">
      <template #trigger>
        <FluffmindIconButton class="block-more" :label="label" data-testid="block-more">
          <span class="i-lucide-ellipsis" aria-hidden="true" />
        </FluffmindIconButton>
      </template>
      <template v-for="(item, i) in items" :key="item">
        <FluffmindMenuSeparator v-if="item === 'deleteFile' && i > 0" />
        <FluffmindMenuItem :icon="ICONS[item]" :danger="item === 'deleteFile'" @select="select(item)">
          {{ t(`menu.${item}`) }}
        </FluffmindMenuItem>
      </template>
    </FluffmindMenu>
  </div>
</template>
