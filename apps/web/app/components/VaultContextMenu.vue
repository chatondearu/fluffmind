<script setup lang="ts">
import {
  FluffmindIconButton,
  FluffmindMenu,
  FluffmindMenuItem,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import type { VaultTreeNode } from '../utils/vault-tree'

const props = defineProps<{
  node: VaultTreeNode
}>()

const emit = defineEmits<{
  newPage: [folder: string | null]
  newFolder: [parent: string | null]
  rename: [node: VaultTreeNode]
  delete: [node: VaultTreeNode]
}>()

const { t } = useI18n()

const folderPath = computed(() => props.node.kind === 'folder' ? (props.node.path || null) : null)
const label = computed(() => t('tree.actionsFor', { name: props.node.kind === 'folder' ? props.node.name : props.node.title }))
</script>

<template>
  <FluffmindMenu :label="label" align="end">
    <template #trigger>
      <!-- Shown on row hover, and whenever it has keyboard focus or its menu is open. -->
      <FluffmindIconButton
        :label="label"
        size="sm"
        class="opacity-0 transition-opacity group-hover:opacity-100 focus-visible:opacity-100 data-[state=open]:opacity-100"
      >
        <span class="i-lucide-ellipsis" aria-hidden="true" />
      </FluffmindIconButton>
    </template>
    <template v-if="node.kind === 'folder'">
      <FluffmindMenuItem icon="i-lucide-file-plus" @select="emit('newPage', folderPath)">
        {{ t('tree.newNote') }}
      </FluffmindMenuItem>
      <FluffmindMenuItem icon="i-lucide-folder-plus" @select="emit('newFolder', folderPath)">
        {{ t('tree.newSubfolder') }}
      </FluffmindMenuItem>
      <FluffmindMenuItem v-if="folderPath" icon="i-lucide-pencil" @select="emit('rename', node)">
        {{ t('tree.renameFolder') }}
      </FluffmindMenuItem>
      <FluffmindMenuItem v-if="folderPath" icon="i-lucide-trash-2" danger @select="emit('delete', node)">
        {{ t('tree.deleteFolder') }}
      </FluffmindMenuItem>
    </template>
    <template v-else>
      <FluffmindMenuItem icon="i-lucide-pencil" @select="emit('rename', node)">
        {{ t('tree.renameNote') }}
      </FluffmindMenuItem>
      <FluffmindMenuItem icon="i-lucide-trash-2" danger @select="emit('delete', node)">
        {{ t('tree.deleteNote') }}
      </FluffmindMenuItem>
    </template>
  </FluffmindMenu>
</template>
