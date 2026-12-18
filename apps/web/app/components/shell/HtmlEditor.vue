<script setup lang="ts">
import { FluffmindButton, FluffmindConfirmDialog } from '@fluffmind/design-system/src/components'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watchEffect } from 'vue'
import { useI18n } from 'vue-i18n'

import { useLeaveGuard } from '../../composables/useLeaveGuard'
import { decodePage, lineEnding, MAX_PAGE_BYTES, pageHash, saveRefusal } from '../../utils/html-page'
import { remoteFailure } from '../../utils/remotes'
import type { RemoteFailure } from '../../utils/remotes'
import type { HtmlEditor } from '../../utils/source-view/html'
import { onWindowClose } from '../../utils/window-close'

// The HTML source of a vault page (ADR-030 amended, card html-pages-edit): CodeMirror's HTML
// mode in its own lazy chunk, only for a writer (the page gives it to nobody else). Saving is
// explicit (Save, ⌘/Ctrl+S): `PUT /api/pages/<path>` with the `ETag` it read, so a change made
// elsewhere is a 409 shown here, never overwritten. A failed chunk or a file that is not plain
// UTF-8 with one line ending is a message, never a textarea: a textarea would rewrite the bytes.
const props = defineProps<{ vault: string, path: string, label: string }>()
const emit = defineEmits<{ state: [state: { dirty: boolean, saving: boolean }] }>()

const { t } = useI18n()
const host = ref<HTMLElement | null>(null)
const editor = shallowRef<HtmlEditor | null>(null)
const phase = ref<'loading' | 'ready' | 'mixed' | 'binary' | 'failed'>('loading')
const refusal = ref('')
const remote = ref<RemoteFailure | null>(null)
const dirty = ref(false)
const saving = ref(false)
// The ETag of the bytes the editor started from; each save answers the next.
let hash = ''
let version = 0
let unmounted = false

const unsaved = computed(() => dirty.value)
watchEffect(() => emit('state', { dirty: dirty.value, saving: saving.value }))

// No `flush`: saving is explicit (maintainer, 2026-12-18), so leaving with edits asks, never saves.
const { leaving, settle } = useLeaveGuard({ unsaved: () => unsaved.value, routes: true })
// The desktop window has no beforeunload (ADR-027): its close asks in the app.
onWindowClose({ unsaved: () => unsaved.value })

function phrases(): Record<string, string> {
  return {
    'Find': t('shell.sourceView.find'),
    'Previous match': t('shell.sourceView.previous'),
    'Next match': t('shell.sourceView.next'),
    'close': t('shell.sourceView.close'),
    'current match': t('shell.sourceView.currentMatch'),
    'on line': t('shell.sourceView.onLine'),
    'Control character': t('shell.sourceView.controlCharacter'),
  }
}

async function load(): Promise<void> {
  phase.value = 'loading'
  refusal.value = ''
  let answer
  try {
    answer = await $fetch.raw<ArrayBuffer>(htmlPageApi(props.vault, props.path), { responseType: 'arrayBuffer' })
  }
  catch {
    phase.value = 'failed'
    return
  }
  const text = answer._data ? decodePage(answer._data) : null
  if (text === null) {
    phase.value = 'binary'
    return
  }
  const eol = lineEnding(text)
  if (eol === null) {
    phase.value = 'mixed'
    return
  }
  let chunk: typeof import('../../utils/source-view/html')
  try {
    chunk = await import('../../utils/source-view/html')
  }
  catch {
    phase.value = 'failed'
    return
  }
  if (unmounted) return
  hash = pageHash(answer.headers.get('etag'))
  phase.value = 'ready'
  await nextTick()
  editor.value?.destroy()
  editor.value = chunk.createHtmlEditor({
    parent: host.value!,
    doc: text,
    lineSeparator: eol,
    label: props.label,
    phrases: phrases(),
    onChange: () => {
      version++
      dirty.value = true
    },
    onSave: () => void save(),
  })
  dirty.value = false
  editor.value.focus()
}

async function save(): Promise<void> {
  const current = editor.value
  if (!current || saving.value || !dirty.value) return
  const text = current.text()
  if (new TextEncoder().encode(text).length > MAX_PAGE_BYTES) {
    refusal.value = 'tooLarge'
    return
  }
  const sent = version
  saving.value = true
  refusal.value = ''
  remote.value = null
  try {
    const answer = await $fetch<{ contentHash: string }>(htmlPageApi(props.vault, props.path), {
      method: 'PUT',
      body: { text, expectedContentHash: hash },
    })
    hash = answer.contentHash
    // Typed since the request went out: still unsaved.
    dirty.value = version !== sent
  }
  catch (error) {
    remote.value = remoteFailure(error)
    if (!remote.value) {
      const e = error as { statusCode?: number, data?: { reason?: unknown } }
      refusal.value = saveRefusal(e.statusCode, e.data?.reason)
    }
  }
  finally {
    saving.value = false
  }
}

onMounted(load)
onBeforeUnmount(() => {
  unmounted = true
  editor.value?.destroy()
})

defineExpose({ save })
</script>

<template>
  <div class="html-editor" data-testid="html-editor">
    <p v-if="phase === 'loading'" class="caption" role="status">
      {{ t('htmlPage.edit.loading') }}
    </p>
    <div v-else-if="phase !== 'ready'" class="html-editor-refused" role="alert" data-testid="html-editor-refused">
      <p>{{ t(`htmlPage.edit.refused.${phase}`) }}</p>
      <FluffmindButton v-if="phase === 'failed'" variant="secondary" @click="load">
        {{ t('shell.loadFailed.retry') }}
      </FluffmindButton>
    </div>
    <ShellRemoteUnsaved v-if="remote" :failure="remote" @retry="save" />
    <div v-else-if="refusal" class="save-error" role="alert" data-testid="html-editor-error">
      {{ t(`htmlPage.edit.error.${refusal}`) }}
      <FluffmindButton v-if="refusal === 'conflict' || refusal === 'gone'" variant="secondary" @click="load">
        {{ t('htmlPage.edit.reload') }}
      </FluffmindButton>
    </div>
    <div v-show="phase === 'ready'" ref="host" class="html-editor-host" />
    <FluffmindConfirmDialog
      v-model:open="leaving"
      :title="t('htmlPage.edit.leaveTitle')"
      :description="t('htmlPage.edit.leaveBody')"
      :confirm-label="t('board.leave')"
      :cancel-label="t('board.stay')"
      :close-label="t('common.close')"
      danger
      @confirm="settle(true)"
    />
  </div>
</template>

<style scoped>
.html-editor {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-height: 0;
  overflow: auto;
}

.html-editor-refused,
.html-editor .save-error {
  margin: 0;
  padding: var(--fm-space-sm) var(--fm-space-md);
}
</style>
