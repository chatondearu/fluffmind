<script setup lang="ts">
import { FluffmindContextMenu, FluffmindIconButton, FluffmindMenu } from '@fluffmind/design-system/src/components'
import { fileSize } from '@fluffmind/editor-blocks/src/files'
import { useI18n } from 'vue-i18n'

import { isPdfAttachment } from '../utils/attachments'
import { rowMenu, type VaultRights } from '../utils/tree-menu'
import type { VaultTreeNode } from '../utils/vault-tree'

// One file-tree row: a folder is a button (`aria-expanded`), a note a link (`aria-current`), an
// attachment file (MR2) a link to the raw file, which a plain click opens in the app instead
// (card media-5: `/v/<vault>/f/<path>`; Alt-click the right pane, media-6; ⌘/Ctrl-, Shift- and
// middle-click keep the raw file in a new tab or window, the browser's own handling). Its menu (PRD-047 D1a) opens three ways
// with the same items: the `⋯` button (shown on hover and keyboard focus, always on touch), a
// right-click and a long press. A reader's folder row has no menu.
const props = defineProps<{
  node: VaultTreeNode
  vault: string
  activeId: string | null
  /** The attachment the media page shows, for its row's `aria-current`. */
  activeFile: string | null
  isExpanded: (path: string) => boolean
  rights: VaultRights
}>()

const emit = defineEmits<{
  toggle: [path: string]
}>()

const { t } = useI18n()
const { onNoteClick, openSplit } = useShell()
const folder = computed(() => props.node.kind === 'folder')
const file = computed(() => props.node.kind === 'file')
/** An HTML page row (ADR-033): a link to its frame, with no menu and no drag yet. */
const html = computed(() => props.node.kind === 'html')
const kind = computed(() => folder.value ? 'folder' : file.value ? 'file' : 'note')
const open = computed(() => folder.value && props.isExpanded(props.node.path))
const path = computed(() => props.node.kind === 'page' ? props.node.noteId! : props.node.path)
const hasMenu = computed(() => !html.value && (!folder.value || rowMenu('folder', props.rights).length > 0))
// A file drags where its vault lets files move (never a remote vault's: its relay refuses).
const draggable = computed(() => dragOn.value && !html.value && (!file.value || props.rights.files))
// Name and size, always (decision 2, MR2): a hover tells what the file is even when its name fits.
const fileTip = computed(() => file.value ? `${props.node.name} · ${fileSize(props.node.size ?? 0)}` : undefined)
const label = computed(() => t('tree.actionsFor', { name: props.node.title }))

/**
 * A plain left click shows the file in the content view, Alt-click in the right pane next to the
 * note (card media-6; in place without one); ⌘/Ctrl and Shift are left to the browser.
 */
function openFile(event: MouseEvent) {
  if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey) return
  event.preventDefault()
  if (event.altKey) void openSplit(props.vault, props.node.path, true)
  else void navigateTo(filePath(props.vault, props.node.path))
}

// Drag and drop (card M3): the row drags (its link does not, so no URL travels with it); a
// folder row takes a drop (`useTreeDrag`).
const { enabled: dragOn, over, refused, start, hover, leave, drop, end } = useTreeDrag()

const row = ref<HTMLElement | null>(null)
// Esc (or an item) closes the context menu: the focus goes back to the row's link or button.
function focusRow(event: Event) {
  if (event.defaultPrevented) return
  event.preventDefault()
  row.value?.querySelector<HTMLElement>('.sb-row')?.focus()
}
</script>

<template>
  <li>
    <FluffmindContextMenu :label="label" :disabled="!hasMenu" @close-auto-focus="focusRow">
      <template #trigger>
        <div
          ref="row"
          class="tree-row"
          :class="{ 'drop-target': folder && over === node.path }"
          :data-drop="folder && refused === node.path ? 'none' : undefined"
          :data-path="path"
          :draggable="draggable ? 'true' : undefined"
          @dragstart="start($event, path, folder, file)"
          @dragend="end"
          @dragover="folder && hover($event, node.path)"
          @dragleave="folder && leave($event, node.path)"
          @drop="folder && drop($event, node.path)"
        >
          <button
            v-if="folder"
            type="button"
            class="sb-row"
            :aria-expanded="open"
            @click="emit('toggle', node.path)"
          >
            <span :class="open ? 'i-lucide-chevron-down' : 'i-lucide-chevron-right'" class="icon" aria-hidden="true" />
            <span class="i-lucide-folder icon" aria-hidden="true" />
            <ShellRowName :text="node.name" />
          </button>
          <template v-else-if="html">
            <span class="spacer" />
            <NuxtLink
              :to="htmlPagePath(vault, node.path)"
              class="sb-row"
              :aria-current="node.path === activeFile ? 'page' : undefined"
              :draggable="dragOn ? 'false' : undefined"
            >
              <span class="i-lucide-file-code icon" aria-hidden="true" />
              <ShellRowName :text="node.name" />
            </NuxtLink>
          </template>
          <template v-else-if="file">
            <span class="spacer" />
            <a
              :href="attachmentApi(vault, node.path)"
              target="_blank"
              rel="noopener noreferrer"
              class="sb-row"
              :aria-current="node.path === activeFile ? 'page' : undefined"
              :draggable="draggable ? 'false' : undefined"
              @click="openFile"
            >
              <span :class="isPdfAttachment(node.path) ? 'i-lucide-file-text' : 'i-lucide-image'" class="icon" aria-hidden="true" />
              <ShellRowName :text="node.name" :tip="fileTip" />
            </a>
          </template>
          <template v-else>
            <span class="spacer" />
            <NuxtLink
              :to="notePath(vault, node.noteId!)"
              class="sb-row"
              :aria-current="node.noteId === activeId ? 'page' : undefined"
              :draggable="dragOn ? 'false' : undefined"
              @click="onNoteClick($event, vault, node.noteId!)"
            >
              <span :class="node.board ? 'i-lucide-square-kanban' : 'i-lucide-file'" class="icon" aria-hidden="true" />
              <ShellRowName :text="node.title" />
            </NuxtLink>
          </template>
          <span v-if="hasMenu" class="row-actions">
            <ShellNoteMenu v-if="!folder && !file" :id="path" :vault="vault" :title="node.title" :label="label" />
            <FluffmindMenu v-else :label="t('shell.actionsFor', { title: node.title })" align="end">
              <template #trigger>
                <FluffmindIconButton :label="label">
                  <span class="i-lucide-ellipsis" aria-hidden="true" />
                </FluffmindIconButton>
              </template>
              <ShellRowMenuItems :vault="vault" :kind="kind" :path="path" :title="node.title" />
            </FluffmindMenu>
          </span>
        </div>
      </template>
      <ShellRowMenuItems :vault="vault" :kind="kind" :path="path" :title="node.title" />
    </FluffmindContextMenu>
    <ul v-if="open" class="tree">
      <VaultTreeItem
        v-for="child in node.children"
        :key="`${child.kind}:${child.path}`"
        :node="child"
        :vault="vault"
        :active-id="activeId"
        :active-file="activeFile"
        :is-expanded="isExpanded"
        :rights="rights"
        @toggle="emit('toggle', $event)"
      />
    </ul>
  </li>
</template>
