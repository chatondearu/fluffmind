<script setup lang="ts">
import { FluffmindButton, FluffmindDialog, FluffmindTextField } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

// The editor's `inline-prompt` (BlockEditor): a note link (the toolbar's wikilink button, a
// note link block) picks its note in the palette's link mode (UI-4); `[[` in a line picks a
// note or, with `fileLink`, a vault file (card A3); `/embed` picks a vault file in the palette's
// `file` mode (MR4); a web link asks for its URL.
interface Prompt { kind: 'link' | 'wikilink' | 'reference' | 'embed', confirm: (value: string | null) => void }

const props = defineProps<{
  /** A picked vault file → the Markdown to write (`attachmentLink`); absent: notes only. */
  fileLink?: (path: string) => string
  /** `/embed` (PRD-048 § 6): the note's folder (its files first), and a picked file → its note-relative path. */
  embed?: { near: string, path: (path: string) => string }
}>()

const { t } = useI18n()
const palette = usePalette()

const open = ref(false)
const url = ref('')
let confirm: Prompt['confirm'] | null = null

function request(prompt: Prompt) {
  if (prompt.kind === 'wikilink') {
    palette.open('link', { onPick: id => prompt.confirm(id), onCancel: () => prompt.confirm(null) })
    return
  }
  if (prompt.kind === 'reference') {
    const fileLink = props.fileLink
    palette.open('link', {
      onPick: id => prompt.confirm(`[[${id}]]`),
      onPickFile: fileLink && (path => prompt.confirm(fileLink(path))),
      onCancel: () => prompt.confirm(null),
    })
    return
  }
  if (prompt.kind === 'embed') {
    const embed = props.embed
    if (!embed) return prompt.confirm(null)
    palette.open('file', { near: embed.near, onPickFile: path => prompt.confirm(embed.path(path)), onCancel: () => prompt.confirm(null) })
    return
  }
  confirm = prompt.confirm
  url.value = ''
  open.value = true
}

function submit() {
  const value = url.value.trim()
  if (!value) return
  confirm?.(value)
  open.value = false
}

watch(open, (isOpen) => {
  // Closing without a URL still settles the editor's pending request (a no-op after submit).
  if (!isOpen) {
    confirm?.(null)
    confirm = null
  }
})

defineExpose({ request })
</script>

<template>
  <FluffmindDialog v-model:open="open" :title="t('notePage.linkUrl')" :close-label="t('common.close')" @submit="submit">
    <FluffmindTextField v-model="url" :aria-label="t('notePage.linkUrl')" :placeholder="t('notePage.linkUrlPlaceholder')" autocomplete="off" />
    <template #actions>
      <FluffmindButton variant="secondary" @click="open = false">
        {{ t('dialog.cancel') }}
      </FluffmindButton>
      <FluffmindButton type="submit" :disabled="!url.trim()">
        {{ t('dialog.ok') }}
      </FluffmindButton>
    </template>
  </FluffmindDialog>
</template>
