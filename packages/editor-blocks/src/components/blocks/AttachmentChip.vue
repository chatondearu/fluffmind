<script setup lang="ts">
import { computed } from 'vue'

import { useEditorT } from '../../editor-i18n'
import { type FileView, fileHref, fileSize, isImageTarget } from '../../files'

// DESIGN.md `attachment-chip` (ADR-029 § 6): type icon, name, size; the whole chip is the link
// to the file (new tab). Unresolved: the `broken-embed` look, not a link. `data-vault-file` names
// the vault file for the host (the app: a click the media page, Alt-click the right pane).
const props = defineProps<{
  name: string
  /** What the link resolves to; null while the vault's file list loads. */
  view: FileView | null
}>()

const t = useEditorT()

const href = computed(() => fileHref(props.view))

const size = computed(() => {
  const v = props.view
  return v && !('broken' in v) && typeof v.size === 'number' ? fileSize(v.size) : ''
})

/** Why the link opens nothing (no file, several, a refused path). */
const reason = computed(() => {
  const v = props.view
  if (!v || !('broken' in v) || v.open) return ''
  if (v.broken === 'ambiguous') return t('image.ambiguous', { count: v.count ?? 2, name: props.name })
  return v.broken === 'unsafe' ? t('file.unsafe') : t('image.missing')
})

// Full class names, so UnoCSS finds each icon.
const icon = computed(() => {
  if (reason.value) return 'i-lucide-file-x'
  const v = props.view
  if (v && 'pdf' in v) return 'i-lucide-file-text'
  return isImageTarget(v && 'path' in v && v.path ? v.path : props.name) ? 'i-lucide-file-image' : 'i-lucide-file'
})
</script>

<template>
  <span v-if="reason" class="attachment-chip broken" data-testid="attachment-chip">
    <span :class="icon" class="chip-icon" aria-hidden="true" />
    <span class="chip-name">{{ name }}</span>
    <span class="chip-size">{{ reason }}</span>
  </span>
  <a
    v-else-if="href"
    class="attachment-chip"
    :href="href"
    :aria-label="size ? t('file.chip', { name, size }) : undefined"
    target="_blank"
    rel="noopener noreferrer"
    :data-vault-file="view && 'path' in view ? view.path : undefined"
    data-testid="attachment-chip"
  >
    <span :class="icon" class="chip-icon" aria-hidden="true" />
    <span class="chip-name">{{ name }}</span>
    <template v-if="size">
      <span class="chip-dot" aria-hidden="true">·</span>
      <span class="chip-size">{{ size }}</span>
    </template>
  </a>
  <!-- The vault's file list is still loading. -->
  <span v-else class="attachment-chip" data-testid="attachment-chip">
    <span :class="icon" class="chip-icon" aria-hidden="true" />
    <span class="chip-name">{{ name }}</span>
  </span>
</template>
