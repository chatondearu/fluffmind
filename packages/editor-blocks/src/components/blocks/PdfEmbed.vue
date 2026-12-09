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
        <a :href="file.pdf" target="_blank" rel="noopener noreferrer">{{ t('image.open') }}</a>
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
      <a :href="file.pdf" target="_blank" rel="noopener noreferrer">{{ t('image.open') }}</a>
    </FluffmindButton>
  </div>
</template>
