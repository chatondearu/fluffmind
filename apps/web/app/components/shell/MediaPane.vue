<script setup lang="ts">
import { FluffmindButton } from '@fluffmind/design-system/src/components'
import { provideEditorTranslate } from '@fluffmind/editor-blocks'
import PdfEmbed from '@fluffmind/editor-blocks/src/components/blocks/PdfEmbed.vue'
import { fileSize } from '@fluffmind/editor-blocks/src/files'
import { useI18n } from 'vue-i18n'

import { useAttachments } from '../../composables/useAttachments'
import { isPdfAttachment, safeVaultPath } from '../../utils/attachments'
import { parentFolder } from '../../utils/palette'
import { remoteFailure } from '../../utils/remotes'

// An attachment in the media viewer (card media-5): name, size and folder, the tree row's
// actions, then the image (fit to the pane, a click toggles its actual size) or the PDF viewer
// of note embeds. An SVG stays an `<img>`: never inline. Pane 0 is the media page
// (`/v/<vault>/f/<path>`), pane 1 the split's right pane next to a note (card media-6).
const props = defineProps<{ vault: string, path: string, pane: 0 | 1 }>()

const { t } = useI18n()
provideEditorTranslate((key, params) => t(`editor.${key}`, params ?? {}))
const { closeSplit } = useShell()
const mobile = useMobile()
const { readOnly } = useVaults()
const { attachments, error, refresh } = useAttachments(() => props.vault)

const name = computed(() => props.path.slice(props.path.lastIndexOf('/') + 1))
const folders = computed(() => parentFolder(props.path).split('/').filter(Boolean))
const entry = computed(() => attachments.value?.find(a => a.path === props.path))
const url = computed(() => attachmentApi(props.vault, props.path))
const pdf = computed(() => isPdfAttachment(props.path))
/** The browser could not load the file: the list is fetched again, to tell "gone" from "offline". */
const broken = ref(false)
function failed() {
  broken.value = true
  void refresh()
}
// A remote vault's server that could not be reached is not a missing file (RS5).
const unavailable = computed(() => remoteFailure(error.value))
// A path the index never lists (a dot segment) renders nothing: no `src` the browser resolves
// elsewhere on this origin.
const missing = computed(() => !unavailable.value && (!safeVaultPath(props.path) || broken.value || (!!attachments.value && !entry.value)))
async function retry() {
  await refresh()
  broken.value = false
}
const meta = computed(() => [entry.value && fileSize(entry.value.size), parentFolder(props.path) || t('tree.vaultRoot')].filter(Boolean).join(' · '))
const zoomed = ref(false)
if (props.pane === 0) useViewTitle(() => missing.value ? t('media.missing.heading') : name.value)
</script>

<template>
  <section class="pane" :aria-label="name" :data-pane="pane">
    <ShellPaneHeader
      :folders="folders"
      :current="name"
      :read-only="readOnly && !missing && !unavailable"
      :closable="pane === 1"
      @close="closeSplit"
    />
    <ShellPage wide>
      <ShellRemoteUnavailable v-if="unavailable" :failure="unavailable" @retry="retry" />
      <div v-else-if="missing" class="empty" data-testid="empty-state">
        <span class="i-lucide-file-x icon" aria-hidden="true" />
        <h2>{{ t('media.missing.heading') }}</h2>
        <i18n-t keypath="media.missing.body" tag="p">
          <template #path>
            <code>{{ path }}</code>
          </template>
        </i18n-t>
        <!-- On the right, the pane's close button is the way out: the note on the left stays. -->
        <FluffmindButton v-if="pane === 0" size="lg" as-child>
          <NuxtLink :to="`/v/${encodeURIComponent(vault)}`">{{ t('media.missing.home') }}</NuxtLink>
        </FluffmindButton>
      </div>
      <div v-else class="media" data-testid="media-view">
        <h1 class="page-title media-title">
          {{ name }}
        </h1>
        <p class="caption media-meta" data-testid="media-meta">
          {{ meta }}
        </p>
        <!-- Below 768px the actions come after the file, near the thumbs (DESIGN.md § Mobile). -->
        <ShellMediaActions v-if="!mobile" :vault="vault" :path="path" :name="name" />
        <PdfEmbed v-if="pdf" :file="{ pdf: url, path, size: entry?.size ?? 0 }" />
        <div v-else class="media-stage" :class="{ 'media-zoomed': zoomed }">
          <button
            type="button"
            class="media-zoom"
            :aria-pressed="zoomed"
            :aria-label="t('media.actualSize')"
            :title="t('media.actualSize')"
            @click="zoomed = !zoomed"
          >
            <img :src="url" :alt="name" referrerpolicy="no-referrer" data-testid="media-image" @error="failed">
          </button>
        </div>
        <ShellMediaActions v-if="mobile" :vault="vault" :path="path" :name="name" />
      </div>
    </ShellPage>
  </section>
</template>
