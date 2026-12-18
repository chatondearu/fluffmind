<script setup lang="ts">
import { FluffmindButton } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { usePages } from '../../composables/usePages'
import { safeVaultPath } from '../../utils/attachments'
import { MAX_PAGE_BYTES, PAGE_SANDBOX } from '../../utils/html-page'
import { parentFolder } from '../../utils/palette'
import { remoteFailure } from '../../utils/remotes'

// A vault HTML page in its sandboxed frame (ADR-033). The label is app chrome, outside the
// frame, so the page cannot draw over it.
const props = defineProps<{ vault: string, path: string }>()

const { t } = useI18n()
const { readOnly } = useVaults()
const { pages, error, refresh } = usePages(() => props.vault)

const name = computed(() => props.path.slice(props.path.lastIndexOf('/') + 1))
const folders = computed(() => parentFolder(props.path).split('/').filter(Boolean))
const entry = computed(() => pages.value?.find(p => p.path === props.path))
const unavailable = computed(() => remoteFailure(error.value))
const missing = computed(() => !unavailable.value && (!safeVaultPath(props.path) || (!!pages.value && !entry.value)))
const tooLarge = computed(() => (entry.value?.size ?? 0) > MAX_PAGE_BYTES)
useViewTitle(() => missing.value ? t('media.missing.heading') : name.value)
</script>

<template>
  <section class="pane html-page" :aria-label="name">
    <ShellPaneHeader
      :folders="folders"
      :current="name"
      :read-only="readOnly && !missing && !unavailable"
    />
    <ShellPage v-if="unavailable || missing || tooLarge" wide>
      <ShellRemoteUnavailable v-if="unavailable" :failure="unavailable" @retry="refresh" />
      <div v-else class="empty" data-testid="empty-state">
        <span class="i-lucide-file-x icon" aria-hidden="true" />
        <h2>{{ missing ? t('media.missing.heading') : t('htmlPage.tooLarge.heading') }}</h2>
        <i18n-t :keypath="missing ? 'media.missing.body' : 'htmlPage.tooLarge.body'" tag="p">
          <template #path>
            <code>{{ path }}</code>
          </template>
        </i18n-t>
        <FluffmindButton size="lg" as-child>
          <NuxtLink :to="`/v/${encodeURIComponent(vault)}`">{{ t('media.missing.home') }}</NuxtLink>
        </FluffmindButton>
      </div>
    </ShellPage>
    <template v-else-if="entry">
      <p class="caption html-page-label" data-testid="html-page-label">
        <span class="i-lucide-shield" aria-hidden="true" />
        {{ t('htmlPage.label', { name }) }}
      </p>
      <iframe
        class="html-page-frame"
        data-testid="html-page-frame"
        :title="name"
        :sandbox="PAGE_SANDBOX"
        allow=""
        referrerpolicy="no-referrer"
        :src="htmlPageApi(vault, path)"
      />
    </template>
  </section>
</template>

<style scoped>
/* The frame fills what the header and the label leave. */
.html-page {
  display: flex;
  flex-direction: column;
  min-height: 0;
  height: 100%;
}

.html-page-label {
  display: flex;
  align-items: center;
  gap: var(--fm-space-xs);
  margin: 0;
  padding: var(--fm-space-xs) var(--fm-space-md);
  border-bottom: 0.0625rem solid var(--fm-hairline);
}

.html-page-frame {
  flex: 1;
  width: 100%;
  min-height: var(--fm-page-frame-min-height);
  border: 0;
  background: var(--fm-surface);
}
</style>
