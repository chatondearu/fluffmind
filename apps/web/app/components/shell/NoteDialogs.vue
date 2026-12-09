<script setup lang="ts">
import {
  FluffmindButton,
  FluffmindConfirmDialog,
  FluffmindDialog,
  FluffmindTextField,
  useToast,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { refusedMessage } from '../../utils/remotes'

// Rename… and Delete… of a note, opened from any note menu (the sidebar row, the top bar).
const { t } = useI18n()
const toast = useToast()
const { state, noteMoved } = useShell()

const vaultId = useVaultId()
const { data: notes } = useVaultNotes(() => state.value.renaming?.vault ?? vaultId.value)

const renameOpen = computed({
  get: () => !!state.value.renaming,
  set: (open) => { if (!open) state.value.renaming = null },
})
const path = ref('')
const pathError = ref('')
watch(() => state.value.renaming, (note) => {
  path.value = note?.id ?? ''
  pathError.value = ''
})

async function rename() {
  const note = state.value.renaming
  if (!note) return
  const target = path.value.trim().replace(/^\/+|\/+$/g, '').replace(/\.md$/i, '')
  if (!target || target === note.id) {
    state.value.renaming = null
    return
  }
  if (notes.value?.notes.some(n => n.id === target)) {
    pathError.value = t('shell.rename.exists', { path: target })
    return
  }
  try {
    await $fetch(noteApi(note.vault, note.id), { method: 'PATCH', body: { newId: target } })
  }
  catch (error) {
    const data = (error as { data?: { message?: string } }).data
    pathError.value = refusedMessage(error, t) ?? data?.message ?? t('sidebar.actionFailed')
    return
  }
  state.value.renaming = null
  await noteMoved(note.vault, note.id, target)
}

const deleteOpen = computed({
  get: () => !!state.value.deleting,
  set: (open) => { if (!open) state.value.deleting = null },
})
const deleting = ref(state.value.deleting)
watch(() => state.value.deleting, (note) => {
  if (note) deleting.value = note
})

async function remove() {
  const note = deleting.value
  if (!note) return
  try {
    // `body: {}` sends JSON: the Rust front door refuses other writes (CSRF guard).
    await $fetch(noteApi(note.vault, note.id), { method: 'DELETE', body: {} })
  }
  catch (error) {
    toast.show(refusedMessage(error, t) ?? t('sidebar.actionFailed'), 'error')
    return
  }
  toast.show(t('shell.delete.done', { path: `${note.id}.md` }))
  await noteMoved(note.vault, note.id, null)
}
</script>

<template>
  <FluffmindDialog
    v-model:open="renameOpen"
    :title="t('shell.rename.title')"
    :close-label="t('common.close')"
    @submit="rename"
  >
    <FluffmindTextField
      v-model="path"
      :label="t('shell.rename.path')"
      :help="t('shell.rename.help', { path: `${state.renaming?.id ?? ''}.md` })"
      :error="pathError"
      autocomplete="off"
      spellcheck="false"
      @input="pathError = ''"
    />
    <template #actions>
      <FluffmindButton variant="secondary" @click="renameOpen = false">
        {{ t('dialog.cancel') }}
      </FluffmindButton>
      <FluffmindButton type="submit">
        {{ t('dialog.rename') }}
      </FluffmindButton>
    </template>
  </FluffmindDialog>

  <FluffmindConfirmDialog
    v-model:open="deleteOpen"
    danger
    :title="t('shell.delete.title', { title: deleting?.title ?? '' })"
    :description="t('shell.delete.description', { path: `${deleting?.id ?? ''}.md` })"
    :confirm-label="t('sidebar.delete')"
    :cancel-label="t('dialog.cancel')"
    :close-label="t('common.close')"
    @confirm="remove"
  />
</template>
