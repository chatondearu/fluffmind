<script setup lang="ts">
import { FluffmindButton, FluffmindConfirmDialog, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { refreshVaultNotes } from '../../../composables/useVaultTree'
import { hasHistory } from '../../../utils/history'
import { refusedMessage, remoteFailure, type RemoteFailure } from '../../../utils/remotes'
import { rightsIn } from '../../../utils/tree-menu'
import {
  encodeFilePath,
  firstPreview,
  formatSize,
  previewKind,
  syncTarget,
  type Restored,
  type TrashEntry,
  type TrashFile,
  type TrashPage,
} from '../../../utils/trash'

// Recently deleted (card history-5, DESIGN.md `trash-view`, ADR-036 § 6, 9): what was deleted in
// this vault, newest first; a writer restores, deletes for good or empties it. One page per vault.
definePageMeta({ key: route => String(route.params.vault) })

const { t, locale } = useI18n()
const toast = useToast()
const route = useRoute()
const vault = computed(() => String(route.params.vault))
watch(vault, v => rememberVaultId(v), { immediate: true })
const { vaults } = useVaults()
const rights = computed(() => rightsIn(vaults.value, vault.value))
const supported = computed(() => hasHistory(vaults.value.find(v => v.id === vault.value)))
useViewTitle(() => t('trash.title'))

const entries = ref<TrashEntry[]>([])
const next = ref<number | null>(null)
const loading = ref(true)
const unavailable = ref<RemoteFailure | null>(null)
const error = ref('')
const busy = ref(false)
const selected = ref<TrashEntry | null>(null)
const files = ref<TrashFile[]>([])
const shown = ref<TrashFile | null>(null)
const text = ref('')
const asking = ref<'delete' | 'empty' | null>(null)
/** A later selection or reload wins over an answer still on its way. */
let turn = 0

const api = (path: string) => vaultApi(vault.value, path)
const fileUrl = (entry: TrashEntry, file: TrashFile) => api(`trash/${entry.id}/files/${encodeFilePath(file.path)}`)

function failure(e: unknown): string {
  return refusedMessage(e, t) ?? (e as { data?: { error?: string } }).data?.error ?? t('trash.failed')
}

async function load(before: number | null = null) {
  const mine = ++turn
  loading.value = true
  try {
    const page = await $fetch<TrashPage>(api(`trash${before ? `?before=${before}` : ''}`))
    if (mine !== turn) return
    entries.value = before ? [...entries.value, ...page.entries] : page.entries
    next.value = page.next
    unavailable.value = null
    error.value = ''
    // The selection follows the list: an entry restored or deleted elsewhere closes.
    if (selected.value && !entries.value.some(e => e.id === selected.value?.id) && !page.next) clearSelection()
  }
  catch (e) {
    if (mine !== turn) return
    unavailable.value = remoteFailure(e)
    if (!unavailable.value) error.value = failure(e)
  }
  finally {
    if (mine === turn) loading.value = false
  }
}

function clearSelection() {
  selected.value = null
  files.value = []
  shown.value = null
  text.value = ''
}

async function preview(entry: TrashEntry, file: TrashFile | null) {
  shown.value = file
  text.value = ''
  if (!file || previewKind(file) !== 'text') return
  try {
    const read = await $fetch<string>(fileUrl(entry, file), { responseType: 'text' })
    if (selected.value?.id === entry.id && shown.value?.path === file.path) text.value = read.replace(new RegExp(`^${String.fromCharCode(0xFEFF)}`), '')
  }
  catch (e) {
    error.value = failure(e)
  }
}

async function select(entry: TrashEntry) {
  selected.value = entry
  files.value = []
  error.value = ''
  try {
    const list = await $fetch<TrashFile[]>(api(`trash/${entry.id}`))
    if (selected.value?.id !== entry.id) return
    files.value = list
    await preview(entry, firstPreview(list))
  }
  catch (e) {
    if (selected.value?.id === entry.id) error.value = failure(e)
  }
}

async function restore(entry: TrashEntry) {
  if (busy.value) return
  busy.value = true
  error.value = ''
  try {
    // No dialog: the toast says where it landed (PRD-054 H4 b').
    const { path, renamed } = await $fetch<Restored>(api(`trash/${entry.id}/restore`), { method: 'POST', body: {} })
    toast.show(t(renamed ? 'trash.restoredAs' : 'trash.restoredTo', { path }))
    clearSelection()
    void refreshVaultNotes(vault.value)
    await load()
    focusList()
  }
  catch (e) {
    error.value = failure(e)
  }
  finally {
    busy.value = false
  }
}

async function confirmed() {
  const what = asking.value
  if (!what || busy.value) return
  busy.value = true
  error.value = ''
  try {
    if (what === 'empty') {
      await $fetch(api('trash/empty'), { method: 'POST', body: {} })
      toast.show(t('trash.emptied'))
    }
    else if (selected.value) {
      await $fetch(api(`trash/${selected.value.id}`), { method: 'DELETE', body: {} })
      toast.show(t('trash.deleted'))
    }
    clearSelection()
    await load()
    focusList()
  }
  catch (e) {
    error.value = failure(e)
  }
  finally {
    busy.value = false
  }
}

async function focusList() {
  await nextTick()
  document.getElementById('trash-title')?.focus()
}

onMounted(() => void load())
// Live: a delete, restore or empty from any window (`reason: "trash"`), and a stream that came back.
useVaultInvalidate(vault, (event) => {
  if (event.reason === 'trash' || event.reason === 'index') void load()
})

const when = (at: number) => new Date(at * 1000).toLocaleString(locale.value, { dateStyle: 'medium', timeStyle: 'short' })
const kind = (entry: TrashEntry) => t(`trash.kind.${['note', 'folder', 'attachment', 'page'].includes(entry.kind) ? entry.kind : 'file'}`)
function by(entry: TrashEntry) {
  const target = syncTarget(entry)
  if (target) return t('trash.bySync', { name: target })
  return entry.by?.name ?? t('history.unknownAuthor')
}
const contents = (entry: TrashEntry) => `${t('trash.files', { n: entry.files }, entry.files)} · ${formatSize(entry.size)}`

const confirm = computed(() => asking.value === 'empty'
  ? { title: t('trash.emptyTitle'), body: t('trash.emptyBody'), label: t('trash.emptyConfirm') }
  : { title: t('trash.deleteTitle'), body: t('trash.deleteBody', { path: selected.value?.path ?? '' }), label: t('trash.deleteConfirm') })
</script>

<template>
  <section class="pane" :aria-label="t('trash.title')">
    <ShellPaneHeader :folders="[]" :current="t('trash.title')" />
    <ShellPage>
      <div class="page-spacer" />
      <h1 id="trash-title" class="page-title" tabindex="-1">
        {{ t('trash.title') }}
      </h1>

      <ShellRemoteUnavailable v-if="unavailable" :failure="unavailable" @retry="load()" />
      <div v-else-if="!supported" class="empty" data-testid="empty-state">
        <span class="i-lucide-trash-2 icon" aria-hidden="true" />
        <h2>{{ t('trash.unsupportedHeading') }}</h2>
        <p>{{ t('trash.unsupportedBody') }}</p>
      </div>
      <template v-else>
        <p class="caption">
          {{ t('trash.intro') }}
        </p>
        <p v-if="error" class="save-error" role="alert">
          {{ error }}
        </p>

        <ul v-if="entries.length" class="trash-list" :aria-label="t('trash.listLabel')">
          <li v-for="entry in entries" :key="entry.id">
            <button
              type="button"
              class="trash-row"
              :aria-current="selected?.id === entry.id ? 'true' : undefined"
              data-testid="trash-row"
              @click="select(entry)"
            >
              <span class="tag" data-c="gray">{{ kind(entry) }}</span>
              <span class="trash-path">{{ entry.path }}</span>
              <span class="caption trash-meta">{{ by(entry) }} · {{ when(entry.at) }} · {{ contents(entry) }}</span>
            </button>
          </li>
        </ul>
        <p v-if="loading && !entries.length" class="caption" role="status">
          {{ t('history.loading') }}
        </p>
        <div v-else-if="!entries.length && !error" class="empty" data-testid="empty-state">
          <span class="i-lucide-trash-2 icon" aria-hidden="true" />
          <h2>{{ t('trash.emptyHeading') }}</h2>
          <p>{{ t('trash.emptyText') }}</p>
        </div>
        <FluffmindButton v-if="next" variant="secondary" :disabled="loading" @click="load(next)">
          {{ t('trash.older') }}
        </FluffmindButton>

        <section v-if="selected" class="trash-detail" :aria-label="t('trash.detail', { path: selected.path })">
          <h2 class="trash-detail-title">
            {{ selected.path }}
          </h2>
          <p class="caption">
            {{ kind(selected) }} · {{ by(selected) }} · {{ when(selected.at) }} · {{ contents(selected) }}
          </p>
          <ul v-if="files.length > 1" class="trash-files" :aria-label="t('trash.filesLabel')">
            <li v-for="file in files.filter(f => previewKind(f) !== 'none')" :key="file.path">
              <button type="button" class="trash-file" :aria-pressed="shown?.path === file.path" @click="preview(selected, file)">
                <span class="trash-path">{{ file.path }}</span>
                <span class="caption">{{ formatSize(file.size) }}</span>
              </button>
            </li>
          </ul>
          <template v-if="shown">
            <pre v-if="previewKind(shown) === 'text'" class="history-text" tabindex="0" role="region" :aria-label="t('trash.preview')">{{ text }}</pre>
            <img
              v-else-if="previewKind(shown) === 'image'"
              class="trash-image"
              :src="fileUrl(selected, shown)"
              :alt="shown.path"
              referrerpolicy="no-referrer"
            >
            <a v-else class="trash-download" :href="fileUrl(selected, shown)" download>
              <span class="i-lucide-download" aria-hidden="true" />
              {{ t('trash.download', { name: shown.path.slice(shown.path.lastIndexOf('/') + 1) }) }}
            </a>
          </template>
          <!-- The actions come last: near the thumbs on a phone (DESIGN.md § Responsive). -->
          <div v-if="rights.write" class="trash-actions">
            <FluffmindButton variant="danger" :disabled="busy" @click="asking = 'delete'">
              {{ t('trash.delete') }}
            </FluffmindButton>
            <FluffmindButton :disabled="busy" @click="restore(selected)">
              {{ t('trash.restore') }}
            </FluffmindButton>
          </div>
        </section>

        <div v-if="rights.write && entries.length" class="trash-actions">
          <FluffmindButton variant="danger" :disabled="busy" @click="asking = 'empty'">
            {{ t('trash.empty') }}
          </FluffmindButton>
        </div>
      </template>
    </ShellPage>

    <FluffmindConfirmDialog
      :open="asking !== null"
      danger
      :title="confirm.title"
      :description="confirm.body"
      :confirm-label="confirm.label"
      :cancel-label="t('dialog.cancel')"
      :close-label="t('common.close')"
      @update:open="!$event && (asking = null)"
      @confirm="confirmed"
    />
  </section>
</template>
