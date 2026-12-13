<script setup lang="ts">
import { FluffmindButton, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { cachedAttachments } from '../../composables/useAttachments'
import { attachmentLink } from '../../utils/attachments'
import { rightsIn, rowMenu, type RowAction } from '../../utils/tree-menu'

// The media page's actions (card media-5): the tree file row's items, with the same rights
// (`rowMenu('file', …)`): Open in new tab and Copy link for anyone, Move to…, Rename… and
// Delete… for a writer on a local vault. Rename and Delete open the shell's dialogs. No
// "Open to the right": the split is a note-page feature (media-6 C1.1), so `split` has no action.
const props = defineProps<{ vault: string, path: string, name: string }>()

const { t } = useI18n()
const toast = useToast()
const { state, moveTo } = useShell()
const { vaults } = useVaults()
const items = computed(() => rowMenu('file', rightsIn(vaults.value, props.vault))
  .filter((a): a is Exclude<RowAction, 'separator'> => a !== 'separator'))

function copyLink() {
  const text = attachmentLink('', props.path, cachedAttachments(props.vault) ?? [])
  void toast.copy(text, t('common.copied', { value: text }), t('common.copyFailed'))
}

const ACTIONS = computed<Partial<Record<RowAction, { icon: string, label: string, run: () => unknown }>>>(() => ({
  copyLink: { icon: 'i-lucide-link', label: t('shell.menu.copyLink'), run: copyLink },
  move: { icon: 'i-lucide-folder-input', label: t('tree.menu.move'), run: () => moveTo(props.vault, props.path, false, true) },
  rename: { icon: 'i-lucide-pencil', label: t('shell.menu.rename'), run: () => { state.value.renaming = { vault: props.vault, id: props.path, file: true } } },
  delete: { icon: 'i-lucide-trash-2', label: t('shell.menu.delete'), run: () => { state.value.deleting = { vault: props.vault, id: props.path, title: props.name, file: true } } },
}))
</script>

<template>
  <div class="media-actions" role="group" :aria-label="t('media.actions')" data-testid="media-actions">
    <template v-for="action in items" :key="action">
      <FluffmindButton v-if="action === 'openFile'" variant="ghost" size="sm" as-child>
        <a :href="attachmentApi(vault, path)" target="_blank" rel="noopener noreferrer">
          <span class="i-lucide-external-link icon" aria-hidden="true" />
          {{ t('media.openNewTab') }}
        </a>
      </FluffmindButton>
      <FluffmindButton v-else-if="ACTIONS[action]" :variant="action === 'delete' ? 'danger' : 'ghost'" size="sm" @click="ACTIONS[action]!.run()">
        <span :class="ACTIONS[action]!.icon" class="icon" aria-hidden="true" />
        {{ ACTIONS[action]!.label }}
      </FluffmindButton>
    </template>
  </div>
</template>
