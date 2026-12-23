<script setup lang="ts">
import { FluffmindButton } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { usePages } from '../../composables/usePages'
import { safeVaultPath } from '../../utils/attachments'
import { canEditPage, MAX_PAGE_BYTES, PAGE_SANDBOX } from '../../utils/html-page'
import { canShare } from '../../utils/page-links'
import { parentFolder } from '../../utils/palette'
import { remoteFailure } from '../../utils/remotes'

// A vault HTML page in its sandboxed frame (ADR-033). The label is app chrome, outside the
// frame, so the page cannot draw over it.
const props = defineProps<{ vault: string, path: string }>()

const { t } = useI18n()
const { readOnly, vaults, session } = useVaults()
const { pages, error, refresh } = usePages(() => props.vault)
const mobile = useMobile()

const name = computed(() => props.path.slice(props.path.lastIndexOf('/') + 1))
const folders = computed(() => parentFolder(props.path).split('/').filter(Boolean))
const entry = computed(() => pages.value?.find(p => p.path === props.path))
const unavailable = computed(() => remoteFailure(error.value))
const missing = computed(() => !unavailable.value && (!safeVaultPath(props.path) || (!!pages.value && !entry.value)))
const tooLarge = computed(() => (entry.value?.size ?? 0) > MAX_PAGE_BYTES)
useViewTitle(() => missing.value ? t('media.missing.heading') : name.value)

// Only a writer is offered the editor (card html-pages-edit): a reader never loads its chunk.
// Once opened it stays mounted, hidden in View, so unsaved text and undo survive a toggle; the
// frame is rebuilt on each switch back and shows the saved page.
const canEdit = computed(() => canEditPage(vaults.value, props.vault))
const editing = ref(false)
const opened = ref(false)
const editor = ref<{ save: () => Promise<void> } | null>(null)
const state = ref({ dirty: false, saving: false })
const showState = computed(() => (unavailable.value || missing.value || tooLarge.value) && !state.value.dirty)

function toggle() {
  editing.value = !editing.value
  opened.value ||= editing.value
}

// An owner of a local vault (so a writer: the bar is there) also gets "Share…" (ADR-033).
const shareable = computed(() => canShare(vaults.value, session.value, props.vault))
const sharing = ref(false)
</script>

<template>
  <section class="pane html-page" :aria-label="name">
    <ShellPaneHeader
      :folders="folders"
      :current="name"
      :read-only="readOnly && !missing && !unavailable"
    />
    <ShellPage v-if="showState" wide>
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
    <template v-else-if="entry || opened">
      <!-- Edit | View and Save: at the bottom below 768px (DESIGN.md § Responsive), so after the content. -->
      <div v-if="canEdit && !mobile" class="html-page-bar" data-testid="html-page-bar">
        <FluffmindButton variant="secondary" data-testid="html-page-toggle" @click="toggle">
          {{ editing ? t('htmlPage.edit.view') : t('htmlPage.edit.edit') }}
        </FluffmindButton>
        <FluffmindButton v-if="shareable" variant="secondary" data-testid="html-page-share" @click="sharing = true">
          {{ t('htmlPage.share.button') }}
        </FluffmindButton>
        <FluffmindButton v-if="editing" :disabled="!state.dirty || state.saving" data-testid="html-page-save" @click="editor?.save()">
          {{ state.saving ? t('htmlPage.edit.saving') : t('htmlPage.edit.save') }}
        </FluffmindButton>
        <span v-if="editing && state.dirty" class="caption" role="status">{{ t('htmlPage.edit.unsaved') }}</span>
      </div>
      <p class="caption html-page-label" data-testid="html-page-label">
        <span class="i-lucide-shield" aria-hidden="true" />
        {{ t('htmlPage.label', { name }) }}
      </p>
      <ShellHtmlEditor
        v-if="opened"
        v-show="editing"
        ref="editor"
        :vault="vault"
        :path="path"
        :label="t('htmlPage.edit.label', { name })"
        @state="state = $event"
      />
      <iframe
        v-if="!editing"
        class="html-page-frame"
        data-testid="html-page-frame"
        :title="name"
        :sandbox="PAGE_SANDBOX"
        allow=""
        referrerpolicy="no-referrer"
        :src="htmlPageApi(vault, path)"
      />
      <div v-if="canEdit && mobile" class="html-page-bar" data-testid="html-page-bar">
        <FluffmindButton variant="secondary" data-testid="html-page-toggle" @click="toggle">
          {{ editing ? t('htmlPage.edit.view') : t('htmlPage.edit.edit') }}
        </FluffmindButton>
        <FluffmindButton v-if="shareable" variant="secondary" data-testid="html-page-share" @click="sharing = true">
          {{ t('htmlPage.share.button') }}
        </FluffmindButton>
        <FluffmindButton v-if="editing" :disabled="!state.dirty || state.saving" data-testid="html-page-save" @click="editor?.save()">
          {{ state.saving ? t('htmlPage.edit.saving') : t('htmlPage.edit.save') }}
        </FluffmindButton>
        <span v-if="editing && state.dirty" class="caption" role="status">{{ t('htmlPage.edit.unsaved') }}</span>
      </div>
    </template>
    <ShellPageShare v-if="shareable" :key="path" v-model:open="sharing" :vault="vault" :path="path" />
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

.html-page-bar {
  display: flex;
  align-items: center;
  gap: var(--fm-space-sm);
  padding: var(--fm-space-xs) var(--fm-space-md);
  border-bottom: 0.0625rem solid var(--fm-hairline);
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
