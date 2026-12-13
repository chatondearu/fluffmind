<script setup lang="ts">
import { FluffmindButton } from '@fluffmind/design-system/src/components'
import { useMediaQuery } from '@vueuse/core'
import { computed, inject } from 'vue'

import { blockEditorContextKey } from '../../block-editor-context'
import { useEditorT } from '../../editor-i18n'
import { fileSize, pdfLayout } from '../../files'

// A vault PDF on its own line (ADR-026 § 5, DESIGN.md `pdf-frame` / `attachment-card`): the
// browser's viewer in a frame with no `sandbox` (it breaks the viewers; the response's CSP and
// `nosniff` are the safety), or a card. `file.pdf` is only ever the host's attachment URL.
// `data-vault-file` names the vault file for the host (the app: a click the media page, Alt-click the right pane).
const props = defineProps<{
  file: { pdf: string, path: string, size: number }
}>()

const editor = inject(blockEditorContextKey, null)
const t = useEditorT()
const name = computed(() => props.file.path.slice(props.file.path.lastIndexOf('/') + 1))
const narrow = useMediaQuery('(max-width: 47.99rem)')
const layout = computed(() => pdfLayout(narrow.value, typeof navigator === 'undefined' ? undefined : navigator.pdfViewerEnabled))
/** "Delete file" (a writer's, PRD-046 Q5): the host confirms, as from the block menu. */
const remove = computed(() => editor?.readonly.value ? undefined : editor?.files.value?.remove)
</script>

<template>
  <div v-if="layout === 'frame'" class="pdf-frame" data-testid="pdf-frame">
    <div class="file-bar">
      <span class="i-lucide-file-text file-icon" aria-hidden="true" />
      <span class="file-name">{{ name }}</span>
      <FluffmindButton v-if="remove" variant="ghost" size="sm" @click="remove(file.path)">
        {{ t('menu.deleteFile') }}
      </FluffmindButton>
      <FluffmindButton variant="ghost" size="sm" as-child>
        <a :href="file.pdf" target="_blank" rel="noopener noreferrer" :data-vault-file="file.path">{{ t('image.open') }}</a>
      </FluffmindButton>
    </div>
    <iframe :src="file.pdf" :title="name" class="pdf-view" />
  </div>
  <div v-else class="attachment-card" data-testid="attachment-card">
    <span class="i-lucide-file-text card-icon" aria-hidden="true" />
    <span class="file-name">
      <span class="card-name">{{ name }}</span>
      <span class="card-size">{{ fileSize(file.size) }}</span>
    </span>
    <FluffmindButton v-if="remove" variant="ghost" size="sm" @click="remove(file.path)">
      {{ t('menu.deleteFile') }}
    </FluffmindButton>
    <FluffmindButton variant="ghost" size="sm" as-child>
      <a :href="file.pdf" target="_blank" rel="noopener noreferrer" :data-vault-file="file.path">{{ t('image.open') }}</a>
    </FluffmindButton>
  </div>
</template>

<style>
/* DESIGN.md `pdf-frame`, `attachment-card` (card A3). Here, not in BlockEditor.vue: the app's
   media page (card media-5) shows a PDF without an editor. */
.pdf-frame { overflow: hidden; border: 0.0625rem solid var(--fm-hairline); border-radius: var(--fm-radius-md); }
.pdf-frame .file-bar { display: flex; align-items: center; gap: var(--fm-space-xs); padding: var(--fm-space-xxs) var(--fm-space-xs); border-bottom: 0.0625rem solid var(--fm-hairline); font-size: var(--fm-text-ui); }
.pdf-frame .file-icon { width: 1rem; height: 1rem; flex: none; color: var(--fm-slate); }
.pdf-frame .pdf-view { display: block; width: 100%; aspect-ratio: 4 / 3; max-height: 70vh; border: 0; }
.attachment-card { display: flex; align-items: center; gap: var(--fm-space-xs); padding: var(--fm-space-sm); border: 0.0625rem solid var(--fm-hairline); border-radius: var(--fm-radius-md); }
.attachment-card .card-icon { width: 1.25rem; height: 1.25rem; flex: none; color: var(--fm-slate); }
.attachment-card .file-name { display: flex; flex-direction: column; }
.attachment-card .card-name { font-size: var(--fm-text-ui); font-weight: 500; color: var(--fm-ink); }
.attachment-card .card-size { font-size: var(--fm-text-caption); color: var(--fm-slate); }
.pdf-frame .file-name, .attachment-card .file-name { flex: 1; min-width: 0; overflow-wrap: anywhere; }
</style>
