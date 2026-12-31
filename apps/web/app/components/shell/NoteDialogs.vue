<script setup lang="ts">
import {
  FluffmindButton,
  FluffmindConfirmDialog,
  FluffmindDialog,
  FluffmindTextField,
  useToast,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { useAttachments } from '../../composables/useAttachments'
import { usePages } from '../../composables/usePages'
import { flushNotes } from '../../composables/useOpenNotes'
import { vaultInfo } from '../../composables/useVaults'
import { notesOf, refreshVaultNotes, setFolderExpanded } from '../../composables/useVaultTree'
import { hasHistory } from '../../utils/history'
import { parentFolder } from '../../utils/palette'
import { showsGit } from '../../utils/platform'
import { refusedMessage } from '../../utils/remotes'
import { refusal, renamedFilePath, splitFileName } from '../../utils/tree-menu'
import { tooLargeForTrash } from '../../utils/trash'

// Rename…, Delete… and New folder here of a note or folder, opened from any row menu (the
// sidebar tree, the top bar). Rename changes the name only, in the same folder (PRD-047 Q3).
const { t } = useI18n()
const toast = useToast()
const { state, itemMoved, fileMoved, relocate, answerMove } = useShell()
const askOpen = computed({
  get: () => state.value.askingMove,
  set: (open) => { if (!open) answerMove(false) },
})
const vaultId = useVaultId()
const { session } = useVaults()

/** Why a write was refused, as a sentence. */
function refusedText(error: unknown, params: { name: string, folder: string }) {
  const data = (error as { data?: { error?: string } }).data
  return refusal(error, t, params) ?? refusedMessage(error, t) ?? data?.error ?? t('sidebar.actionFailed')
}
const name = (path: string) => path.slice(path.lastIndexOf('/') + 1)
/** A folder as the dialogs say it: "Vault root" for the vault's first content root or root (Q4). */
const folderText = (vault: string, folder: string) => folder === (vaultInfo(vault)?.roots?.[0] ?? '') ? t('tree.vaultRoot') : folder

const renameOpen = computed({
  get: () => !!state.value.renaming,
  set: (open) => { if (!open) state.value.renaming = null },
})
const newName = ref('')
const nameError = ref('')
// A file's extension is a fixed suffix after the field (MR2): the field holds the stem only.
// Kept while the dialog closes, so the suffix does not blink away.
const fileExt = ref('')
const renameHelp = computed(() => t('tree.rename.help', { folder: folderText(state.value.renaming?.vault ?? '', parentFolder(state.value.renaming?.id ?? '')) }))
watch(() => state.value.renaming, (item) => {
  const split = item?.file ? splitFileName(name(item.id)) : null
  newName.value = item ? (split?.stem ?? name(item.id)) : ''
  if (item) fileExt.value = split?.ext ?? ''
  nameError.value = ''
})

async function rename() {
  const item = state.value.renaming
  if (!item) return
  const typed = newName.value.trim()
  const next = item.folder || item.file ? typed : typed.replace(/\.md$/i, '')
  if (next.includes('/')) {
    nameError.value = t('tree.rename.noSlash')
    return
  }
  if (!next || (item.file ? `${next}${fileExt.value}` : next) === name(item.id)) {
    state.value.renaming = null
    return
  }
  const parent = parentFolder(item.id)
  const refused = await relocate(item.vault, item.id, item.file ? renamedFilePath(item.id, next) : parent ? `${parent}/${next}` : next, !!item.folder, !!item.file)
  if (refused) nameError.value = refused
  else state.value.renaming = null
}

const deleteOpen = computed({
  get: () => !!state.value.deleting,
  set: (open) => { if (!open) state.value.deleting = null },
})
// Kept while the dialog closes, so its text does not go blank.
const deleting = ref(state.value.deleting)
watch(() => state.value.deleting, (item) => {
  if (item) deleting.value = item
})
const { attachments, refresh: refreshFiles } = useAttachments(vaultId)
const { pages, refresh: refreshHtml } = usePages(vaultId)
watch(() => state.value.deleting?.folder, (folder) => {
  if (!folder) return
  void refreshFiles()
  void refreshHtml()
})
/** A folder delete says what goes with it (PRD-047 § 6). */
const deleteDescription = computed(() => {
  const item = deleting.value
  // Where it goes: Recently deleted, or nowhere on a remote server older than the version store.
  const vault = item ? vaultInfo(item.vault) : undefined
  const where = hasHistory(vault) ? t('trash.goesTo') : t('trash.cannotUndo')
  const git = showsGit(session.value, vault)
  // A file: the confirm the editor's "Delete file" shows.
  if (item?.file) return `${t(git ? 'editor.file.deleteBody' : 'phone.editor.file.deleteBody', { path: item.id })} ${where}`
  if (!item?.folder) return `${t(git ? 'shell.delete.description' : 'phone.shell.delete.description', { path: `${item?.id ?? ''}.md` })} ${where}`
  const prefix = `${item.id}/`
  const notes = notesOf(item.vault).filter(n => n.id.startsWith(prefix)).length
  const files = [...attachments.value ?? [], ...pages.value ?? []].filter(a => a.path.startsWith(prefix)).length
  return `${t(git ? 'tree.deleteFolder.description' : 'phone.tree.deleteFolder.description', {
    path: item.id,
    notes: t('tree.notes', { n: notes }, notes),
    files: t('tree.files', { n: files }, files),
  })} ${where}`
})

/** A delete the trash cannot keep (413): a second confirm offers "Delete permanently". */
const permanentOpen = ref(false)

async function remove(permanent = false) {
  const item = deleting.value
  if (!item) return
  // `permanent` skips the trash (ADR-036 § 6); the default body is the plain JSON the guard wants.
  const body = permanent ? { permanent: true } : {}
  if (item.file) {
    try {
      await $fetch(attachmentApi(item.vault, item.id), { method: 'DELETE', body })
    }
    catch (error) {
      if (!permanent && tooLargeForTrash(error)) {
        permanentOpen.value = true
        return
      }
      toast.show(t('editor.file.deleteFailed'), 'error')
      return
    }
    toast.show(t('editor.file.deleted', { path: item.id }))
    await refreshFiles()
    await fileMoved(item.vault, item.id, null, false)
    return
  }
  const folder = !!item.folder
  // An editor still saving would recreate the note (no hash yet) or show a needless conflict.
  if (!await flushNotes(item.vault, item.id, folder)) {
    toast.show(t('tree.unsaved'), 'error')
    return
  }
  try {
    // `body: {}` sends JSON: the Rust front door refuses other writes (CSRF guard).
    await $fetch(folder ? `${folderApi(item.vault, item.id)}&recursive=1` : noteApi(item.vault, item.id), { method: 'DELETE', body })
  }
  catch (error) {
    if (!permanent && tooLargeForTrash(error)) {
      permanentOpen.value = true
      return
    }
    toast.show(refusedText(error, { name: name(item.id), folder: folderText(item.vault, parentFolder(item.id)) }), 'error')
    return
  }
  toast.show(t('shell.delete.done', { path: folder ? item.id : `${item.id}.md` }))
  await itemMoved(item.vault, item.id, null, folder)
}

const folderOpen = computed({
  get: () => !!state.value.creatingFolder,
  set: (open) => { if (!open) state.value.creatingFolder = null },
})
const folderName = ref('')
const folderError = ref('')
watch(() => state.value.creatingFolder, () => {
  folderName.value = ''
  folderError.value = ''
})

async function createFolder() {
  const target = state.value.creatingFolder
  const typed = folderName.value.trim()
  if (!target || !typed) return
  if (typed.includes('/')) {
    folderError.value = t('tree.rename.noSlash')
    return
  }
  const path = target.parent ? `${target.parent}/${typed}` : typed
  try {
    await $fetch(vaultApi(target.vault, 'folders'), { method: 'POST', body: { path } })
  }
  catch (error) {
    folderError.value = refusedText(error, { name: typed, folder: folderText(target.vault, target.parent) })
    return
  }
  state.value.creatingFolder = null
  if (target.parent) setFolderExpanded(target.vault, target.parent, true)
  await refreshVaultNotes(target.vault)
}
</script>

<template>
  <FluffmindDialog
    v-model:open="renameOpen"
    :title="state.renaming?.file ? t('tree.rename.fileTitle') : state.renaming?.folder ? t('tree.rename.folderTitle') : t('shell.rename.title')"
    :close-label="t('common.close')"
    @submit="rename"
  >
    <div class="rename-field">
      <FluffmindTextField
        v-model="newName"
        :label="t('tree.rename.name')"
        :help="state.renaming?.file ? undefined : renameHelp"
        :error="nameError"
        autocomplete="off"
        spellcheck="false"
        @input="nameError = ''"
      />
      <!-- The extension is fixed: shown after the stem, never part of the field. -->
      <span v-if="state.renaming?.file && fileExt" class="rename-ext" data-testid="rename-ext">{{ fileExt }}</span>
    </div>
    <p v-if="state.renaming?.file" class="rename-help">
      {{ renameHelp }}
    </p>
    <template #actions>
      <FluffmindButton variant="secondary" @click="renameOpen = false">
        {{ t('dialog.cancel') }}
      </FluffmindButton>
      <FluffmindButton type="submit">
        {{ t('dialog.rename') }}
      </FluffmindButton>
    </template>
  </FluffmindDialog>

  <FluffmindDialog
    v-model:open="folderOpen"
    :title="t('tree.newFolder.title')"
    :close-label="t('common.close')"
    @submit="createFolder"
  >
    <FluffmindTextField
      v-model="folderName"
      :label="t('tree.rename.name')"
      :help="t('tree.newFolder.help', { folder: folderText(state.creatingFolder?.vault ?? '', state.creatingFolder?.parent ?? '') })"
      :error="folderError"
      autocomplete="off"
      spellcheck="false"
      @input="folderError = ''"
    />
    <template #actions>
      <FluffmindButton variant="secondary" @click="folderOpen = false">
        {{ t('dialog.cancel') }}
      </FluffmindButton>
      <FluffmindButton type="submit">
        {{ t('tree.newFolder.create') }}
      </FluffmindButton>
    </template>
  </FluffmindDialog>

  <FluffmindConfirmDialog
    v-model:open="askOpen"
    :title="t('tree.askMove.title')"
    :description="t('tree.askMove.description')"
    :confirm-label="t('tree.askMove.confirm')"
    :cancel-label="t('dialog.cancel')"
    :close-label="t('common.close')"
    @confirm="answerMove(true)"
  />

  <FluffmindConfirmDialog
    v-model:open="deleteOpen"
    danger
    :title="deleting?.file ? t('editor.file.deleteTitle') : t('shell.delete.title', { title: deleting?.title ?? '' })"
    :description="deleteDescription"
    :confirm-label="deleting?.file ? t('editor.file.deleteConfirm') : t('sidebar.delete')"
    :cancel-label="t('dialog.cancel')"
    :close-label="t('common.close')"
    @confirm="remove()"
  />

  <FluffmindConfirmDialog
    v-model:open="permanentOpen"
    danger
    :title="t('trash.permanentTitle')"
    :description="t('trash.permanentBody', { path: deleting?.id ?? '' })"
    :confirm-label="t('trash.permanentConfirm')"
    :cancel-label="t('dialog.cancel')"
    :close-label="t('common.close')"
    @confirm="remove(true)"
  />
</template>
