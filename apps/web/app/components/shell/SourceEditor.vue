<script setup lang="ts">
import { inject, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'

import type { SourceView } from '../../utils/source-view'
import { openSourceLink } from '../../utils/source-view/matchers'

// The Markdown source view of a note or a board (ADR-030, DESIGN.md `source-view`): today's
// textarea, swapped for CodeMirror once its lazy chunk loads; a failed load keeps the textarea,
// so no edit is lost and the pane is never blank. Its fold and search icons are in uno.config's
// safelist.
const props = defineProps<{
  modelValue: string
  readonly?: boolean
  /** The text area's accessible name ("Markdown source of <title>"). */
  label: string
  /** `[[` typed asks for a link (the palette's link mode): the text to write, or null. */
  pickLink?: () => Promise<string | null> | null
}>()
const emit = defineEmits<{ 'update:modelValue': [value: string] }>()

const { t } = useI18n()
const host = ref<HTMLElement | null>(null)
const textarea = ref<HTMLTextAreaElement | null>(null)
const view = shallowRef<SourceView | null>(null)
// The note pane's link opener (wikilinks and embeds open as in Rendered mode).
const openLink = inject(openSourceLink, undefined)

/** CodeMirror's phrases (its search, fold and announcements) in the app's language. */
function phrases(): Record<string, string> {
  return {
    'Find': t('shell.sourceView.find'),
    'Previous match': t('shell.sourceView.previous'),
    'Next match': t('shell.sourceView.next'),
    'close': t('shell.sourceView.close'),
    'current match': t('shell.sourceView.currentMatch'),
    'on line': t('shell.sourceView.onLine'),
    'Fold properties': t('shell.sourceView.fold'),
    'Unfold properties': t('shell.sourceView.unfold'),
    'Properties folded': t('shell.sourceView.folded'),
    'Properties unfolded': t('shell.sourceView.unfolded'),
    'folded code': t('shell.sourceView.foldedBlock'),
    'unfold': t('shell.sourceView.unfold'),
    'Control character': t('shell.sourceView.controlCharacter'),
  }
}

let unmounted = false
onMounted(async () => {
  let load: typeof import('../../utils/source-view')
  try {
    load = await import('../../utils/source-view')
  }
  catch {
    return // the textarea stays (offline, a chunk gone after a deploy)
  }
  if (unmounted || !host.value) return
  const hadFocus = !!textarea.value && document.activeElement === textarea.value
  view.value = load.createSourceView({
    parent: host.value,
    doc: props.modelValue,
    readonly: !!props.readonly,
    label: props.label,
    phrases: phrases(),
    onChange: text => emit('update:modelValue', text),
    onOpenLink: openLink,
    onPickLink: () => props.pickLink?.() ?? null,
  })
  if (hadFocus) view.value.focus()
})

onBeforeUnmount(() => {
  unmounted = true
  view.value?.destroy()
})

// A reload (another window wrote the file) replaces the text; the editor's own edits come back
// equal and change nothing, so nothing echoes.
watch(() => props.modelValue, text => view.value?.setText(text))
watch(() => props.readonly, readonly => view.value?.setReadonly(!!readonly))
watch(() => props.label, label => view.value?.setLabel(label))
</script>

<template>
  <div class="source-view" data-testid="source-view">
    <textarea
      v-if="!view"
      ref="textarea"
      class="md-source"
      :value="modelValue"
      :aria-label="label"
      spellcheck="false"
      :readonly="readonly"
      @input="emit('update:modelValue', ($event.target as HTMLTextAreaElement).value)"
    />
    <div ref="host" />
  </div>
</template>
