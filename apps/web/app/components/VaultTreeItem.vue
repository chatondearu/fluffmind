<script setup lang="ts">
import { FluffmindContextMenu, FluffmindIconButton, FluffmindMenu } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { rowMenu, type VaultRights } from '../utils/tree-menu'
import type { VaultTreeNode } from '../utils/vault-tree'

// One file-tree row: a folder is a button (`aria-expanded`), a note a link (`aria-current`).
// Its menu (PRD-047 D1a) opens three ways with the same items: the `⋯` button (shown on hover
// and keyboard focus, always on touch), a right-click and a long press. A reader's folder row
// has no menu.
const props = defineProps<{
  node: VaultTreeNode
  vault: string
  activeId: string | null
  isExpanded: (path: string) => boolean
  rights: VaultRights
}>()

const emit = defineEmits<{
  toggle: [path: string]
}>()

const { t } = useI18n()
const { onNoteClick } = useShell()
const folder = computed(() => props.node.kind === 'folder')
const open = computed(() => folder.value && props.isExpanded(props.node.path))
const path = computed(() => folder.value ? props.node.path : props.node.noteId!)
const hasMenu = computed(() => !folder.value || rowMenu('folder', props.rights).length > 0)
const label = computed(() => t('tree.actionsFor', { name: props.node.title }))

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
          :draggable="dragOn ? 'true' : undefined"
          @dragstart="start($event, path, folder)"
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
            <span class="grow">{{ node.name }}</span>
          </button>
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
              <span class="grow">{{ node.title }}</span>
            </NuxtLink>
          </template>
          <span v-if="hasMenu" class="row-actions">
            <ShellNoteMenu v-if="!folder" :id="path" :vault="vault" :title="node.title" :label="label" />
            <FluffmindMenu v-else :label="t('shell.actionsFor', { title: node.title })" align="end">
              <template #trigger>
                <FluffmindIconButton :label="label">
                  <span class="i-lucide-ellipsis" aria-hidden="true" />
                </FluffmindIconButton>
              </template>
              <ShellRowMenuItems :vault="vault" kind="folder" :path="path" :title="node.title" />
            </FluffmindMenu>
          </span>
        </div>
      </template>
      <ShellRowMenuItems :vault="vault" :kind="folder ? 'folder' : 'note'" :path="path" :title="node.title" />
    </FluffmindContextMenu>
    <ul v-if="open" class="tree">
      <VaultTreeItem
        v-for="child in node.children"
        :key="child.path"
        :node="child"
        :vault="vault"
        :active-id="activeId"
        :is-expanded="isExpanded"
        :rights="rights"
        @toggle="emit('toggle', $event)"
      />
    </ul>
  </li>
</template>
