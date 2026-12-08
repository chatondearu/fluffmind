<script setup lang="ts">
import { useI18n } from 'vue-i18n'

import type { VaultTreeNode } from '../utils/vault-tree'

// One file-tree row: a folder is a button (`aria-expanded`), a note a link (`aria-current`)
// with its `⋯` menu, shown on hover and on keyboard focus.
const props = defineProps<{
  node: VaultTreeNode
  vault: string
  activeId: string | null
  isExpanded: (path: string) => boolean
  readOnly: boolean
}>()

const emit = defineEmits<{
  toggle: [path: string]
}>()

const { t } = useI18n()
const { onNoteClick } = useShell()
const open = computed(() => props.node.kind === 'folder' && props.isExpanded(props.node.path))
</script>

<template>
  <li>
    <div class="tree-row">
      <button
        v-if="node.kind === 'folder'"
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
          @click="onNoteClick($event, vault, node.noteId!)"
        >
          <span :class="node.board ? 'i-lucide-square-kanban' : 'i-lucide-file'" class="icon" aria-hidden="true" />
          <span class="grow">{{ node.title }}</span>
        </NuxtLink>
        <span class="row-actions">
          <ShellNoteMenu
            :id="node.noteId!"
            :vault="vault"
            :title="node.title"
            :label="t('tree.actionsFor', { name: node.title })"
            :read-only="readOnly"
          />
        </span>
      </template>
    </div>
    <ul v-if="open" class="tree">
      <VaultTreeItem
        v-for="child in node.children"
        :key="child.path"
        :node="child"
        :vault="vault"
        :active-id="activeId"
        :is-expanded="isExpanded"
        :read-only="readOnly"
        @toggle="emit('toggle', $event)"
      />
    </ul>
  </li>
</template>
