<script setup lang="ts">
import { FluffmindButton } from '@fluffmind/design-system/src/components'
import { provideEditorTranslate } from '@fluffmind/editor-blocks'
import PdfEmbed from '@fluffmind/editor-blocks/src/components/blocks/PdfEmbed.vue'
import { fileSize } from '@fluffmind/editor-blocks/src/files'
import { useI18n } from 'vue-i18n'

import { useAttachments } from '../../../../composables/useAttachments'
import { isPdfAttachment, safeVaultPath } from '../../../../utils/attachments'
import { parentFolder } from '../../../../utils/palette'
import { remoteFailure } from '../../../../utils/remotes'

// An attachment shown in the content view, `/v/<vault>/f/<path>` (card media-5): name, size and
// folder, the tree row's actions, then the image (fit to the page, a click toggles its actual
// size) or the PDF viewer of note embeds. An SVG stays an `<img>`: never inline. The route
// param is `path`, not `slug`, so the shell never takes it for a note (`useShell` `currentNote`).
// One page per file: a rename or move replaces the URL and mounts it afresh.
definePageMeta({ key: route => route.path })

const { t } = useI18n()
provideEditorTranslate((key, params) => t(`editor.${key}`, params ?? {}))
const route = useRoute()
const vault = computed(() => String(route.params.vault))
const path = computed(() => {
  const p = route.params.path
  return Array.isArray(p) ? p.join('/') : String(p)
})
watch(vault, v => rememberVaultId(v), { immediate: true })
const mobile = useMobile()
const { readOnly } = useVaults()
const { attachments, error, refresh } = useAttachments(vault)

const name = computed(() => path.value.slice(path.value.lastIndexOf('/') + 1))
const folders = computed(() => parentFolder(path.value).split('/').filter(Boolean))
const entry = computed(() => attachments.value?.find(a => a.path === path.value))
const url = computed(() => attachmentApi(vault.value, path.value))
const pdf = computed(() => isPdfAttachment(path.value))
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
const missing = computed(() => !unavailable.value && (!safeVaultPath(path.value) || broken.value || (!!attachments.value && !entry.value)))
async function retry() {
  await refresh()
  broken.value = false
}
const meta = computed(() => [entry.value && fileSize(entry.value.size), parentFolder(path.value) || t('tree.vaultRoot')].filter(Boolean).join(' · '))
const zoomed = ref(false)
useViewTitle(() => missing.value ? t('media.missing.heading') : name.value)
</script>

<template>
  <section class="pane" :aria-label="name">
    <ShellPaneHeader :folders="folders" :current="name" :read-only="readOnly && !missing && !unavailable" />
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
        <FluffmindButton size="lg" as-child>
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
