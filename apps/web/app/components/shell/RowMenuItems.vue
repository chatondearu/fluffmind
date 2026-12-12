<script setup lang="ts">
import { FluffmindMenuItem, FluffmindMenuSeparator } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { MOD } from '../../composables/useShell'
import { vaultInfo } from '../../composables/useVaults'
import { rowMenu, vaultRights, type RowAction } from '../../utils/tree-menu'

// The items of a note or folder row (PRD-047 D1a), one list for every way its menu opens: the
// `⋯` button, a right-click and a long press (`VaultTreeItem`), and the top bar's note menu.
const props = withDefaults(defineProps<{
  vault: string
  kind: 'note' | 'folder' | 'root'
  /** The note id, or the folder path ('' for the vault root). */
  path: string
  title: string
  /** The mobile bottom bar's menu: "Attach file" opens the editor's picker (ADR-026). */
  attach?: (() => void) | null
}>(), { attach: null })

const { t } = useI18n()
const { state, go, openSplit, copyLink, showMarkdown, newNote, moveTo } = useShell()
const { vaults } = useVaults()
const { pins, toggle } = usePins(() => props.vault)
const pinned = computed(() => pins.value.includes(props.path))
// A vault not (yet) in the list is read-only once the list is known, as `useVaults().current`.
const items = computed(() => rowMenu(props.kind, vaultRights(vaults.value.find(v => v.id === props.vault) ?? { role: vaults.value.length ? 'read' : 'write' }), {
  pinned: pinned.value,
  attach: !!props.attach,
}))

const folder = computed(() => props.kind === 'folder')
const ITEMS = computed<Record<Exclude<RowAction, 'separator'>, { icon: string, label: string, hint?: string, danger?: boolean, run: () => unknown }>>(() => {
  const { vault, path, title } = props
  const root = props.kind === 'root'
  // The vault root is its first content root when it has some (PRD-047 Q4).
  const parent = root ? (vaultInfo(vault)?.roots?.[0] ?? '') : path
  return {
    attach: { icon: 'i-lucide-paperclip', label: t('shell.attachFile'), run: () => props.attach?.() },
    newTab: { icon: 'i-lucide-plus', label: t('shell.menu.newTab'), hint: t('shell.hint.newTab', { mod: MOD }), run: () => go(vault, path, true) },
    split: { icon: 'i-lucide-columns-2', label: t('shell.menu.openRight'), hint: t('shell.hint.split'), run: () => openSplit(vault, path) },
    copyLink: { icon: 'i-lucide-link', label: t('shell.menu.copyLink'), run: () => copyLink(path) },
    markdown: { icon: 'i-lucide-code', label: t('shell.menu.showMarkdown'), run: () => showMarkdown(vault, path) },
    // Not in the prototype, which shows pins but has no way to set them.
    pin: { icon: 'i-lucide-star', label: t('shell.menu.pin'), run: () => toggle(path) },
    unpin: { icon: 'i-lucide-star-off', label: t('shell.menu.unpin'), run: () => toggle(path) },
    newNote: { icon: 'i-lucide-file-plus', label: t(root ? 'tree.menu.rootNewNote' : 'tree.menu.newNote'), run: () => newNote(vault, parent) },
    newFolder: { icon: 'i-lucide-folder-plus', label: t(root ? 'tree.menu.rootNewFolder' : 'tree.menu.newFolder'), run: () => { state.value.creatingFolder = { vault, parent } } },
    move: { icon: 'i-lucide-folder-input', label: t('tree.menu.move'), run: () => moveTo(vault, path, folder.value) },
    rename: { icon: 'i-lucide-pencil', label: t('shell.menu.rename'), run: () => { state.value.renaming = { vault, id: path, folder: folder.value } } },
    delete: { icon: 'i-lucide-trash-2', label: t('shell.menu.delete'), danger: true, run: () => { state.value.deleting = { vault, id: path, title, folder: folder.value } } },
  }
})

// The mobile drawer sits over the page: the dialog or palette an item opens must not be under it.
function select(action: Exclude<RowAction, 'separator'>) {
  state.value.drawerOpen = false
  ITEMS.value[action].run()
}
</script>

<template>
  <template v-for="(action, i) in items" :key="`${action}-${i}`">
    <FluffmindMenuSeparator v-if="action === 'separator'" />
    <FluffmindMenuItem
      v-else
      :icon="ITEMS[action].icon"
      :hint="ITEMS[action].hint"
      :danger="ITEMS[action].danger"
      @select="select(action)"
    >
      {{ ITEMS[action].label }}
    </FluffmindMenuItem>
  </template>
</template>
