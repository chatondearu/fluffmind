<script setup lang="ts">
import { FluffmindMenuItem, FluffmindMenuSeparator, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { cachedAttachments } from '../../composables/useAttachments'
import { MOD } from '../../composables/useShell'
import { attachmentLink } from '../../utils/attachments'
import { hasHistory } from '../../utils/history'
import { rightsIn, rowMenu, type RowAction } from '../../utils/tree-menu'

// The items of a note or folder row (PRD-047 D1a), one list for every way its menu opens: the
// `⋯` button, a right-click and a long press (`VaultTreeItem`), and the top bar's note menu.
const props = withDefaults(defineProps<{
  vault: string
  kind: 'note' | 'folder' | 'root' | 'file'
  /** The note id, the folder path ('' for the vault root) or the attachment's vault path. */
  path: string
  title: string
  /** The mobile bottom bar's menu: "Attach file" opens the editor's picker (ADR-026). */
  attach?: (() => void) | null
}>(), { attach: null })

const { t } = useI18n()
const toast = useToast()
const { state, go, openSplit, copyLink, showMarkdown, newNote, newFromTemplate, newFolder, moveTo } = useShell()
const { vaults } = useVaults()
const history = useHistoryPanel()
const { pins, toggle } = usePins(() => props.vault)
const pinned = computed(() => pins.value.includes(props.path))
const items = computed(() => rowMenu(props.kind, rightsIn(vaults.value, props.vault), {
  pinned: pinned.value,
  attach: !!props.attach,
  history: hasHistory(vaults.value.find(v => v.id === props.vault)),
}))

const folder = computed(() => props.kind === 'folder')
const file = computed(() => props.kind === 'file')
// "Copy link" of a file writes the Markdown that links it (`[[name]]`), never its URL.
function copyFileLink(path: string) {
  // The list the tree already shows (`useVaultTree` loads it): no fetch per menu.
  const text = attachmentLink('', path, cachedAttachments(props.vault) ?? [])
  void toast.copy(text, t('common.copied', { value: text }), t('common.copyFailed'))
}
const ITEMS = computed<Record<Exclude<RowAction, 'separator'>, { icon: string, label: string, hint?: string, danger?: boolean, run: () => unknown }>>(() => {
  const { vault, path, title } = props
  const root = props.kind === 'root'
  return {
    attach: { icon: 'i-lucide-paperclip', label: t('shell.attachFile'), run: () => props.attach?.() },
    newTab: { icon: 'i-lucide-plus', label: t('shell.menu.newTab'), hint: t('shell.hint.newTab', { mod: MOD }), run: () => go(vault, path, true) },
    split: { icon: 'i-lucide-columns-2', label: t('shell.menu.openRight'), hint: t('shell.hint.split'), run: () => openSplit(vault, path, file.value) },
    openFile: { icon: 'i-lucide-external-link', label: t('tree.menu.openFile'), run: () => { window.open(attachmentApi(vault, path), '_blank', 'noopener,noreferrer') } },
    copyLink: { icon: 'i-lucide-link', label: t('shell.menu.copyLink'), run: () => file.value ? copyFileLink(path) : copyLink(path) },
    markdown: { icon: 'i-lucide-code', label: t('shell.menu.showMarkdown'), run: () => showMarkdown(vault, path) },
    history: { icon: 'i-lucide-history', label: t('history.menu'), run: () => history.open(props.vault, path, title) },
    // Not in the prototype, which shows pins but has no way to set them.
    pin: { icon: 'i-lucide-star', label: t('shell.menu.pin'), run: () => toggle(path) },
    unpin: { icon: 'i-lucide-star-off', label: t('shell.menu.unpin'), run: () => toggle(path) },
    newNote: { icon: 'i-lucide-file-plus', label: t(root ? 'tree.menu.rootNewNote' : 'tree.menu.newNote'), run: () => newNote(vault, path) },
    newFromTemplate: { icon: 'i-lucide-layout-template', label: t(root ? 'tree.menu.rootFromTemplate' : 'tree.menu.newFromTemplate'), run: () => newFromTemplate(vault, path) },
    // `path` is '' for the root: all three resolve it to the first content root (PRD-047 Q4).
    newFolder: { icon: 'i-lucide-folder-plus', label: t(root ? 'tree.menu.rootNewFolder' : 'tree.menu.newFolder'), run: () => newFolder(vault, path) },
    move: { icon: 'i-lucide-folder-input', label: t('tree.menu.move'), run: () => moveTo(vault, path, folder.value, file.value) },
    rename: { icon: 'i-lucide-pencil', label: t('shell.menu.rename'), run: () => { state.value.renaming = { vault, id: path, folder: folder.value, file: file.value } } },
    delete: { icon: 'i-lucide-trash-2', label: t('shell.menu.delete'), danger: true, run: () => { state.value.deleting = { vault, id: path, title, folder: folder.value, file: file.value } } },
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
