<script setup lang="ts">
import { FluffmindIconButton, FluffmindTextField } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { buildVaultTree } from '../utils/vault-tree'
import { noteTags, tagColor, vaultTags } from '../utils/shell'

// The sidebar landmark "Vault" (prototype sidebarHtml). On mobile it is the drawer, in the
// order it shows: the tree scrolls on top, Search / New note / Today's note / Graph and the
// vault switcher sit under it, near the thumbs ("mobile tout en bas", owner 2026-12-07).
const props = defineProps<{ mobile: boolean }>()

const { t } = useI18n()
const route = useRoute()
const { vaultId: vault, readOnly, lockable, team } = useVaults()
const { currentNote, createNote } = useShell()
const { effective: theme, toggle: toggleTheme } = useTheme()
const { notes, tree, isExpanded, setExpanded, expandTo } = useVaultTree(vault)
const { pins } = usePins(vault)

const activeId = computed(() => currentNote.value?.vault === vault.value ? currentNote.value.id : null)
watch(activeId, id => id && expandTo(id), { immediate: true })

// "Search" filters the tree until the command palette (UI-4) takes it over.
const filtering = ref(false)
const query = ref('')
const filterField = ref<{ $el: HTMLElement } | null>(null)
async function search() {
  filtering.value = !filtering.value
  query.value = ''
  await nextTick()
  filterField.value?.$el.querySelector('input')?.focus()
}
const shownTree = computed(() => {
  const q = query.value.trim().toLowerCase()
  if (!q) return tree.value
  return buildVaultTree(notes.value.filter(n => `${n.title} ${n.id} ${noteTags(n).join(' ')}`.toLowerCase().includes(q)))
})
const expanded = (path: string) => !!query.value.trim() || isExpanded(path)

const titleOf = (id: string) => notes.value.find(n => n.id === id)?.title ?? id.split('/').pop()!
const pinned = computed(() => pins.value.filter(id => notes.value.some(n => n.id === id)))
const tags = computed(() => vaultTags(notes.value).slice(0, 8))

function newNote() {
  const base = slugifyNoteId(t('note.untitled'))
  let id = base
  for (let i = 2; notes.value.some(n => n.id === id); i++) id = `${base}-${i}`
  void createNote(vault.value, id, `# ${t('note.untitled')}\n\n`)
}

function todaysNote() {
  const d = new Date()
  const day = [d.getFullYear(), d.getMonth() + 1, d.getDate()].map(n => String(n).padStart(2, '0')).join('-')
  void createNote(vault.value, `journal/${day}`, `---\ntags: [journal]\n---\n# ${day}\n\n- \n`)
}

interface SnapshotStatus { mode: string, status: 'off' | 'unavailable' | 'clean' | 'pending' | 'diverged' | 'error' }
// The sidebar is mounted per vault (layouts/default.vue): its vault never changes.
const snapshot = ref<SnapshotStatus>()
onMounted(async () => {
  snapshot.value = (await $fetch<{ snapshot?: SnapshotStatus }>(vaultApi(vault.value, 'sync-status')).catch(() => null))?.snapshot
})
const snapshotLabel = computed(() => {
  const s = snapshot.value
  if (!s) return ''
  if (s.mode === 'off' || s.status === 'off') return t('sync.snapshot.off')
  return {
    unavailable: t('sync.snapshot.unavailable'),
    clean: t('sync.snapshot.clean'),
    pending: t('sync.snapshot.pending'),
    diverged: t('sync.snapshot.diverged'),
    error: t('sync.snapshot.error'),
  }[s.status]
})
const snapshotDot = computed(() => ({
  off: 'dot-off',
  unavailable: 'dot-off',
  clean: 'dot-ok',
  pending: 'dot-warn',
  diverged: 'dot-error',
  error: 'dot-error',
})[snapshot.value?.mode === 'off' ? 'off' : snapshot.value?.status ?? 'off'])

/** Lock (solo PIN/password) or sign out (team): the binary then serves its own page. */
async function endSession() {
  await $fetch('/logout', { method: 'POST', body: {} }).catch(() => {})
  window.location.reload()
}
</script>

<template>
  <nav :aria-label="t('sidebar.landmark')" class="sidebar">
    <div v-if="!props.mobile" class="sidebar-head">
      <ShellVaultSwitcher />
    </div>
    <div class="sidebar-scroll">
      <div v-if="!props.mobile" class="sb-actions" data-testid="sb-actions">
        <ShellSidebarActions :read-only="readOnly" @search="search" @new-note="newNote" @today="todaysNote" />
      </div>
      <div class="sb-tree">
        <FluffmindTextField
          v-if="filtering"
          ref="filterField"
          v-model="query"
          type="search"
          class="mx-2 mt-2"
          :aria-label="t('sidebar.searchPlaceholder')"
          :placeholder="t('sidebar.searchPlaceholder')"
          @keydown.esc.stop="filtering = false"
        />
        <div v-if="pinned.length" class="sb-section" data-testid="sb-pinned">
          <div class="sb-label">
            {{ t('sidebar.pinned') }}
          </div>
          <NuxtLink v-for="id in pinned" :key="id" :to="notePath(vault, id)" class="sb-row">
            <span class="i-lucide-star icon" aria-hidden="true" />
            <span class="grow">{{ titleOf(id) }}</span>
          </NuxtLink>
        </div>
        <div class="sb-section" data-testid="sb-notes">
          <div class="sb-label">
            <span>{{ t('sidebar.notes') }}</span>
            <FluffmindIconButton v-if="!readOnly" :label="t('tree.newNote')" size="sm" @click="newNote">
              <span class="i-lucide-plus" aria-hidden="true" />
            </FluffmindIconButton>
          </div>
          <ul class="tree">
            <VaultTreeItem
              v-for="node in shownTree"
              :key="node.path"
              :node="node"
              :vault="vault"
              :active-id="activeId"
              :is-expanded="expanded"
              :read-only="readOnly"
              @toggle="path => setExpanded(path, !isExpanded(path))"
            />
          </ul>
        </div>
        <div v-if="tags.length" class="sb-section" data-testid="sb-tags">
          <div class="sb-label">
            {{ t('sidebar.tags') }}
          </div>
          <NuxtLink
            v-for="[tag, count] in tags"
            :key="tag"
            :to="`/v/${encodeURIComponent(vault)}/tag/${encodeURIComponent(tag)}`"
            class="sb-row"
          >
            <span class="dot" :data-c="tagColor(tag)" aria-hidden="true" />
            <span class="grow">{{ tag }}</span>
            <span class="micro">{{ count }}</span>
          </NuxtLink>
        </div>
      </div>
    </div>
    <template v-if="props.mobile">
      <div class="sb-actions" data-testid="sb-actions">
        <ShellSidebarActions :read-only="readOnly" @search="search" @new-note="newNote" @today="todaysNote" />
      </div>
      <div class="sidebar-head">
        <ShellVaultSwitcher />
      </div>
    </template>
    <div class="sidebar-foot">
      <NuxtLink to="/settings/appearance" class="sb-row" :aria-current="route.path.startsWith('/settings') ? 'page' : undefined">
        <span class="i-lucide-settings-2 icon" aria-hidden="true" />
        <span class="grow">{{ t('shell.settings') }}</span>
      </NuxtLink>
      <button type="button" class="sb-row" @click="toggleTheme">
        <span :class="theme === 'dark' ? 'i-lucide-sun' : 'i-lucide-moon'" class="icon" aria-hidden="true" />
        <span class="grow">{{ theme === 'dark' ? t('sidebar.lightTheme') : t('sidebar.darkTheme') }}</span>
      </button>
      <button v-if="lockable" type="button" class="sb-row" @click="endSession">
        <span class="i-lucide-lock icon" aria-hidden="true" />
        <span class="grow">{{ t('sidebar.lock') }}</span>
      </button>
      <button v-else-if="team" type="button" class="sb-row" @click="endSession">
        <span class="i-lucide-log-out icon" aria-hidden="true" />
        <span class="grow">{{ t('sidebar.signOut') }}</span>
      </button>
      <div v-if="snapshot" class="sb-row sb-status" :title="t('sidebar.snapshotStatus')" data-testid="snapshot-status">
        <span class="dot" :class="snapshotDot" aria-hidden="true" />
        <span class="grow caption">{{ snapshotLabel }}</span>
      </div>
    </div>
  </nav>
</template>
