<script setup lang="ts">
import { FluffmindCheckbox, FluffmindTextField } from '@fluffmind/design-system/src/components'
import { computed, inject, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'

import { blockEditorContextKey } from '../../block-editor-context'
import { useEditorT } from '../../editor-i18n'
import { embedSize, imageView } from '../../files'
import { imageBlockKey, imageBlockName } from '../../image-block'
import FileActions from './FileActions.vue'
import PdfEmbed from './PdfEmbed.vue'
import type { BlockNode } from '../../types'

const props = defineProps<{
  block: BlockNode
  index: number
}>()

const emit = defineEmits<{
  update: [block: BlockNode]
  enter: [offset: number]
  shiftEnter: [offset: number]
  backspaceEmpty: []
  deleteBlock: []
  navigate: [direction: 'up' | 'down']
  slashChange: [payload: { active: boolean, query: string, rect: DOMRect | null }]
  blur: []
  focus: []
}>()

const editor = inject(blockEditorContextKey, null)
const t = useEditorT()
const root = ref<HTMLElement | null>(null)
const readonly = computed(() => editor?.readonly.value ?? false)

const url = computed({
  get: () => props.block.url ?? '',
  set: (value: string) => emit('update', { ...props.block, url: value }),
})

const alt = computed({
  get: () => props.block.alt ?? '',
  set: (value: string) => emit('update', { ...props.block, alt: value }),
})

// An image needs alt text, or to be marked decorative (`![](url)`: empty alt on purpose).
// The mark is kept while the note is open; on disk both read as an empty alt.
const decorative = ref(false)
const missingAlt = computed(() => Boolean(url.value.trim()) && !alt.value.trim() && !decorative.value)

const hasUrl = computed(() => Boolean(url.value.trim()))

// Vault files resolve through the host; only a checked URL reaches `src`, and every image,
// SVG included, is shown through `<img>` (scripts never run there; ADR-026 § 5).
const view = computed(() => imageView(url.value, !!props.block.embed, editor?.files.value))
const failed = ref(false)
watch(() => view.value && 'src' in view.value ? view.value.src : '', () => {
  failed.value = false
})
/** `![[photo.png|300]]`: Obsidian's width (and height), in CSS pixels. */
const size = computed(() => embedSize(props.block.size))
const src = computed(() => view.value && 'src' in view.value && !failed.value ? view.value.src : '')
/** A vault PDF: `PdfEmbed` (its frame or card). */
const pdf = computed(() => view.value && 'pdf' in view.value ? view.value : null)
/** Why the target does not show, and where to open the file when it exists. */
const broken = computed(() => {
  const v = view.value
  if (!v || src.value) return null
  if ('src' in v) return { reason: t('image.notShown'), open: v.path ? v.src : undefined }
  if ('pdf' in v) return null
  const name = url.value.trim().split('|')[0]!.split('/').pop()!
  const reason = v.broken === 'ambiguous'
    ? t('image.ambiguous', { count: v.count ?? 2, name })
    : t(`image.${v.broken === 'file' ? 'notShown' : v.broken}`)
  return { reason, open: v.open }
})

/** The block's name for a screen reader (`role="group"`): alt text, else the file name. */
const name = computed(() => imageBlockName(url.value, alt.value) || t('slash.image'))
const menu = computed(() => editor?.menu.value?.blockId === props.block.id ? editor.menu.value : null)

// At rest the block is its image; its fields show while focus is in it (the root included).
const editing = ref(false)

function onFocusIn() {
  editing.value = true
  emit('focus')
}

function onFocusOut() {
  emit('blur')
  // After the move: focus going to another field of the block keeps the form, and a window
  // that loses focus keeps `activeElement`, so the form is still there when it comes back.
  setTimeout(() => {
    editing.value = !!root.value?.contains(document.activeElement)
  }, 0)
}

/** "Edit" (the block menu): the form, the caret in alt text (URL for a PDF, or when decorative). */
async function edit() {
  editing.value = true
  await nextTick()
  const field = root.value?.querySelector<HTMLInputElement>('input[data-field="alt"]:not(:disabled)')
    ?? root.value?.querySelector<HTMLInputElement>('input[data-field="url"]')
  field?.focus()
}

onMounted(() => {
  editor?.registerSurface(props.block.id, {
    focus: () => root.value?.focus(),
    getOffset: () => 0,
    edit,
  })
})

onUnmounted(() => {
  editor?.unregisterSurface(props.block.id)
})

function onKeydown(event: KeyboardEvent) {
  if (editor?.menuKeydown(event)) return
  const onRoot = event.target === root.value
  // A PDF card's (or a broken embed's) buttons and links keep their own keys.
  if ((event.target as Element).closest?.('.pdf-frame, .attachment-card, .broken-embed')) return
  const action = imageBlockKey(event, onRoot)
  if (!action) return
  event.preventDefault()
  // A held Backspace that just emptied the line below never goes on to delete the image.
  if (action === 'delete' && event.repeat) return
  // ⌘/: the block menu (Edit, Turn into, Delete file, Delete block), as on a text line.
  if (action === 'menu') editor?.openBlockMenu(props.block.id, root.value!.getBoundingClientRect())
  // The split offset is in the block's text (its alt): at its end, the alt stays here.
  else if (action === 'enter') emit('enter', alt.value.length)
  else if (action === 'delete') emit('deleteBlock')
  else emit('navigate', action)
}

function setDecorative(value: boolean) {
  decorative.value = value
  if (value) alt.value = ''
}
</script>

<template>
  <p v-if="block.uploading" class="upload-placeholder" role="status" data-testid="upload-placeholder">
    <span class="i-lucide-loader-circle upload-icon" aria-hidden="true" />{{ t('image.uploading', { name: block.uploading }) }}
  </p>
  <FileActions v-else :block="block" :view="view" :name="name" :focus="() => root?.focus()" :edit="edit">
    <div
      ref="root"
      class="image-block"
      :tabindex="readonly ? undefined : 0"
      :role="readonly ? undefined : 'group'"
      :aria-label="readonly ? undefined : name"
      :aria-controls="menu?.listId"
      :aria-activedescendant="menu?.activeId"
      data-testid="image-block"
      @focusin="onFocusIn"
      @focusout="onFocusOut"
      @keydown="readonly || onKeydown($event)"
    >
      <!-- No referrer: a remote image's host never learns the note's address. -->
      <img
        v-if="src"
        :src="src"
        :alt="alt"
        :width="size.width"
        :height="size.height"
        referrerpolicy="no-referrer"
        :data-vault-file="view && 'path' in view ? view.path : undefined"
        class="max-h-64 max-w-full rounded object-contain"
        :class="{ 'self-start': size.width }"
        @error="failed = true"
      >
      <PdfEmbed v-else-if="pdf" :file="pdf" />
      <div v-else-if="broken" class="broken-embed" data-testid="broken-embed">
        <span class="i-lucide-image-off broken-icon" aria-hidden="true" />
        <code class="broken-target">{{ url }}</code>
        <span>{{ broken.reason }}</span>
        <a v-if="broken.open" :href="broken.open" target="_blank" rel="noopener noreferrer">{{ t('image.open') }}</a>
      </div>
      <p
        v-else-if="!hasUrl"
        class="md3-body-sm"
      >
        {{ t('image.empty') }}
      </p>
      <!-- The line's file menu stays off the fields: they keep the browser's own (paste, spelling). -->
      <div v-if="!readonly && editing" class="image-fields" @contextmenu.stop @pointerdown.stop>
        <FluffmindTextField
          v-model="url"
          :type="block.embed ? 'text' : 'url'"
          :label="t('image.url')"
          :placeholder="t('image.urlPlaceholder')"
          data-field="url"
        />
        <!-- A PDF is named by its frame's title (the file name), not by alt text. -->
        <template v-if="!pdf">
          <!-- A missing alt text is a hint while editing, never an error (PRD-048 decision 2). -->
          <FluffmindTextField
            v-model="alt"
            :label="t('image.alt')"
            :placeholder="t('image.altPlaceholder')"
            :disabled="decorative"
            :help="missingAlt ? t('image.altMissing') : undefined"
            data-field="alt"
          />
          <FluffmindCheckbox :model-value="decorative" :label="t('image.decorative')" @update:model-value="setDecorative(!!$event)" />
        </template>
      </div>
    </div>
  </FileActions>
</template>
