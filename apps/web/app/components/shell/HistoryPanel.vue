<script setup lang="ts">
import { FluffmindButton, FluffmindConfirmDialog, FluffmindIconButton, useToast } from '@fluffmind/design-system/src/components'
import { DialogClose, DialogContent, DialogOverlay, DialogPortal, DialogRoot, DialogTitle } from 'reka-ui'
import { useI18n } from 'vue-i18n'

import { flushNotes, noteChanged, openNote } from '../../composables/useOpenNotes'
import { refreshVaultNotes } from '../../composables/useVaultTree'
import { groupByDay, parseVia, type DayGroup, type Version, type VersionPage, type VersionSummary } from '../../utils/history'
import { diffLines, tooLargeToDiff } from '../../utils/line-diff'
import { refusedMessage } from '../../utils/remotes'
import type { NoteDetail } from '../../utils/shell'
import { rightsIn } from '../../utils/tree-menu'

// The History panel (card history-4, DESIGN.md `history-panel`): a note's versions by day, one
// version read-only or compared with the file as it is, restore, and the owners' deletes.
// Mounted per vault (layouts/default.vue).
const { t, locale } = useI18n()
const toast = useToast()
const route = useRoute()
const { request, close } = useHistoryPanel()
const { vaults } = useVaults()

const note = computed(() => request.value && { vault: request.value.vault, id: request.value.id })
const rights = computed(() => rightsIn(vaults.value, request.value?.vault ?? ''))
const owner = computed(() => vaults.value.find(v => v.id === request.value?.vault)?.role === 'owner' && rights.value.write)

const versions = ref<VersionSummary[]>([])
const next = ref<number | null>(null)
const loading = ref(false)
const shown = ref<Version | null>(null)
/** The file as it is now: what "Compare with current" reads, and a closed note's base hash. */
const current = ref<{ text: string, hash: string } | null>(null)
const compare = ref(false)
const error = ref('')
const busy = ref(false)
const asking = ref<'restore' | 'delete' | 'clear' | null>(null)
/** A later open or selection wins over an answer still on its way. */
let turn = 0

const historyApi = (vault: string, path: string) => vaultApi(vault, path)
const listPath = (id: string) => `history?id=${encodeURIComponent(id)}`

function failure(e: unknown): string {
  return refusedMessage(e, t) ?? (e as { data?: { error?: string } }).data?.error ?? t('history.failed')
}

async function load(before: number | null = null) {
  const of = note.value
  if (!of) return
  const mine = turn
  loading.value = true
  try {
    const page = await $fetch<VersionPage>(historyApi(of.vault, `${listPath(of.id)}${before ? `&before=${before}` : ''}`))
    if (mine !== turn) return
    versions.value = before ? [...versions.value, ...page.versions] : page.versions
    next.value = page.next
  }
  catch (e) {
    if (mine === turn) error.value = failure(e)
  }
  finally {
    if (mine === turn) loading.value = false
  }
}

watch(request, async (r) => {
  turn++
  versions.value = []
  next.value = null
  shown.value = null
  current.value = null
  compare.value = false
  error.value = ''
  asking.value = null
  busy.value = false
  if (!r) return
  loading.value = true
  // Edits still in the editor belong to the file the versions are compared with.
  await flushNotes(r.vault, r.id, false)
  if (request.value === r) await load()
})
watch(() => route.path, close)
onBeforeUnmount(close)

async function fetchCurrent(vault: string, id: string) {
  const { note: read } = await $fetch<NoteDetail>(noteApi(vault, id))
  return { text: `${read.frontmatterText ?? ''}${read.content}`, hash: read.contentHash ?? '' }
}

async function select(version: VersionSummary) {
  const of = note.value
  if (!of) return
  const mine = ++turn
  error.value = ''
  compare.value = false
  try {
    const [read, now] = await Promise.all([
      $fetch<Version>(historyApi(of.vault, `history/${version.id}`)),
      fetchCurrent(of.vault, of.id),
    ])
    if (mine !== turn) return
    shown.value = { ...version, ...read, text: read.text.replace(new RegExp(`^${String.fromCharCode(0xFEFF)}`), '') }
    current.value = now
    await nextTick()
    document.getElementById('history-back')?.focus()
  }
  catch (e) {
    if (mine === turn) error.value = failure(e)
  }
}

async function back() {
  const id = shown.value?.id
  turn++
  shown.value = null
  error.value = ''
  await nextTick()
  document.getElementById(`history-version-${id}`)?.focus()
}

const tooLarge = computed(() => !!shown.value && tooLargeToDiff(shown.value.text, current.value?.text ?? ''))
const diff = computed(() => compare.value && shown.value && current.value && !tooLarge.value
  ? diffLines(shown.value.text, current.value.text)
  : null)
const changed = computed(() => diff.value?.some(l => l.kind !== 'same') ?? false)
const MARKS = { same: ' ', removed: '−', added: '+' }

const groups = computed(() => groupByDay(versions.value))
const day = (group: DayGroup) => group.relative
  ? t(`history.${group.relative}`)
  : group.date.toLocaleDateString(locale.value, { weekday: 'long', year: 'numeric', month: 'long', day: 'numeric' })
const time = (at: number) => new Date(at * 1000).toLocaleTimeString(locale.value, { hour: '2-digit', minute: '2-digit' })
const author = (version: VersionSummary) => version.author?.name ?? t('history.unknownAuthor')
function via(version: VersionSummary) {
  const { kind, name } = parseVia(version.via)
  return t(`history.via.${kind}`, { name })
}
const restored = (version: VersionSummary) => version.label?.startsWith('restored ') ?? false
const moment = (version: VersionSummary) => `${new Date(version.at * 1000).toLocaleDateString(locale.value)} ${time(version.at)}`

async function restore() {
  const of = note.value
  const version = shown.value
  if (!of || !version || busy.value) return
  busy.value = true
  error.value = ''
  try {
    // The editor saves first; one that cannot keeps its text, and nothing is written over it.
    if (!await flushNotes(of.vault, of.id, false)) {
      error.value = t('history.unsaved')
      return
    }
    const expectedContentHash = openNote(of.vault, of.id)?.hash() ?? current.value?.hash
    await $fetch(historyApi(of.vault, `history/${version.id}/restore`), { method: 'POST', body: { expectedContentHash } })
    noteChanged(of.vault, of.id)
    void refreshVaultNotes(of.vault)
    toast.show(t('history.restoreDone'))
    close()
  }
  catch (e) {
    const { statusCode, data } = e as { statusCode?: number, data?: { reason?: string } }
    if (statusCode !== 409) {
      error.value = failure(e)
      return
    }
    // The editor's own words: the file changed (or went) since it was read.
    error.value = t(data?.reason === 'gone' ? 'note.gone' : 'note.conflict')
    noteChanged(of.vault, of.id)
    current.value = await fetchCurrent(of.vault, of.id).catch(() => current.value)
  }
  finally {
    busy.value = false
  }
}

async function remove(path: string, done: string) {
  const of = note.value
  if (!of || busy.value) return
  busy.value = true
  error.value = ''
  try {
    await $fetch(historyApi(of.vault, path), { method: 'DELETE', body: {} })
    toast.show(done)
    turn++
    shown.value = null
    await load()
    await nextTick()
    document.getElementById('history-close')?.focus()
  }
  catch (e) {
    error.value = failure(e)
  }
  finally {
    busy.value = false
  }
}

const confirm = computed(() => ({
  restore: { title: t('history.restoreTitle'), body: t('history.restoreBody', { when: shown.value ? moment(shown.value) : '' }), label: t('history.restoreConfirm'), danger: false },
  delete: { title: t('history.deleteTitle'), body: t('history.deleteBody', { when: shown.value ? moment(shown.value) : '' }), label: t('history.deleteConfirm'), danger: true },
  clear: { title: t('history.clearTitle'), body: t('history.clearBody', { title: request.value?.title ?? '' }), label: t('history.clearConfirm'), danger: true },
})[asking.value ?? 'restore'])

function confirmed() {
  if (asking.value === 'restore') void restore()
  else if (asking.value === 'delete' && shown.value) void remove(`history/${shown.value.id}`, t('history.deleted'))
  else if (asking.value === 'clear' && request.value) void remove(listPath(request.value.id), t('history.cleared'))
}

// The request is gone by the time the dialog closes: keep who opened it.
let opener: HTMLElement | null = null
watch(request, (r) => {
  if (r) opener = r.opener
})
function onCloseAutoFocus(event: Event) {
  if (!opener?.isConnected) return
  event.preventDefault()
  opener.focus()
}
</script>

<template>
  <DialogRoot :open="!!request" @update:open="!$event && close()">
    <DialogPortal>
      <DialogOverlay class="scrim history-scrim" />
      <DialogContent class="history-panel" :aria-describedby="undefined" @close-auto-focus="onCloseAutoFocus">
        <header class="history-head">
          <DialogTitle class="history-title">
            {{ t('history.title', { title: request?.title ?? '' }) }}
          </DialogTitle>
          <DialogClose as-child>
            <FluffmindIconButton id="history-close" :label="t('common.close')">
              <span class="i-lucide-x" aria-hidden="true" />
            </FluffmindIconButton>
          </DialogClose>
        </header>

        <p v-if="error" class="save-error history-error" role="alert">
          {{ error }}
        </p>

        <template v-if="shown">
          <div class="history-body">
            <p class="caption history-meta">
              <span>{{ moment(shown) }} · {{ author(shown) }}</span>
              <span class="tag" data-c="gray">{{ via(shown) }}</span>
              <span v-if="restored(shown)" class="tag" data-c="purple">{{ t('history.restored') }}</span>
            </p>
            <p v-if="compare && tooLarge" class="caption">
              {{ t('history.tooLarge') }}
            </p>
            <template v-if="diff">
              <p class="caption">
                {{ changed ? t('history.legend') : t('history.identical') }}
              </p>
              <ol class="history-text history-diff" :aria-label="t('history.diffLabel')">
                <li v-for="(line, i) in diff" :key="i" :data-kind="line.kind">
                  <span class="mark" aria-hidden="true">{{ MARKS[line.kind] }}</span>
                  <span v-if="line.kind !== 'same'" class="sr-only">{{ t(`history.line.${line.kind}`) }}</span>
                  <span class="line">{{ line.text }}</span>
                </li>
              </ol>
            </template>
            <pre v-else class="history-text" tabindex="0" :aria-label="t('history.preview')" role="region">{{ shown.text }}</pre>
          </div>
          <!-- The actions close the panel, near the thumbs on a phone (DESIGN.md § Mobile). -->
          <footer class="history-foot">
            <FluffmindButton id="history-back" variant="ghost" @click="back">
              <span class="i-lucide-arrow-left" aria-hidden="true" />
              {{ t('history.back') }}
            </FluffmindButton>
            <FluffmindButton variant="secondary" :aria-pressed="compare" @click="compare = !compare">
              {{ t('history.compare') }}
            </FluffmindButton>
            <FluffmindButton v-if="owner" variant="danger" :disabled="busy" @click="asking = 'delete'">
              {{ t('history.delete') }}
            </FluffmindButton>
            <FluffmindButton v-if="rights.write" :disabled="busy" @click="asking = 'restore'">
              {{ t('history.restore') }}
            </FluffmindButton>
          </footer>
        </template>

        <template v-else>
          <div class="history-body">
            <section v-for="group in groups" :key="group.day">
              <h3 class="history-day">
                {{ day(group) }}
              </h3>
              <ul class="history-list">
                <li v-for="version in group.versions" :key="version.id">
                  <button :id="`history-version-${version.id}`" type="button" class="history-version" @click="select(version)">
                    <span class="time">{{ time(version.at) }}</span>
                    <span class="author">{{ author(version) }}</span>
                    <span class="tag" data-c="gray">{{ via(version) }}</span>
                    <span v-if="restored(version)" class="tag" data-c="purple">{{ t('history.restored') }}</span>
                  </button>
                </li>
              </ul>
            </section>
            <p v-if="loading" class="caption" role="status">
              {{ t('history.loading') }}
            </p>
            <div v-else-if="!versions.length && !error" class="empty" data-testid="empty-state">
              <span class="i-lucide-history icon" aria-hidden="true" />
              <h3>{{ t('history.emptyHeading') }}</h3>
              <p>{{ t('history.emptyBody') }}</p>
            </div>
          </div>
          <footer v-if="next || (owner && versions.length)" class="history-foot">
            <FluffmindButton v-if="next" variant="secondary" :disabled="loading" @click="load(next)">
              {{ t('history.older') }}
            </FluffmindButton>
            <FluffmindButton v-if="owner && versions.length" variant="danger" :disabled="busy" @click="asking = 'clear'">
              {{ t('history.clear') }}
            </FluffmindButton>
          </footer>
        </template>

        <FluffmindConfirmDialog
          :open="asking !== null"
          :title="confirm.title"
          :description="confirm.body"
          :confirm-label="confirm.label"
          :cancel-label="t('dialog.cancel')"
          :close-label="t('common.close')"
          :danger="confirm.danger"
          @update:open="!$event && (asking = null)"
          @confirm="confirmed"
        />
      </DialogContent>
    </DialogPortal>
  </DialogRoot>
</template>
