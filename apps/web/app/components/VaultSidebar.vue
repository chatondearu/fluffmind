<script setup lang="ts">
import { FluffmindIconButton, FluffmindMenu, useToast } from '@fluffmind/design-system/src/components'
import { useMediaQuery } from '@vueuse/core'
import { useI18n } from 'vue-i18n'

import { provideTreeDrag, ROOT_ZONE } from '../composables/useTreeDrag'
import { endSession } from '../composables/useVaults'
import { hasHistory } from '../utils/history'
import { showsGit } from '../utils/platform'
import { tagColor, vaultTags } from '../utils/shell'
import { snapshotRefusal } from '../utils/snapshot-error'
import { snapshotTone, syncNowOn, syncRights, syncSummary } from '../utils/sync'
import { vaultRights } from '../utils/tree-menu'

// The sidebar landmark "Vault" (prototype sidebarHtml). On mobile it is the drawer, in the
// order it shows: the tree scrolls on top, Search / New note / Today's note / Graph and the
// vault switcher sit under it, near the thumbs ("mobile tout en bas", owner 2026-12-07).
const props = defineProps<{ mobile: boolean }>()

const { t } = useI18n()
const route = useRoute()
const { vaultId: vault, current, readOnly, lockable, team, session } = useVaults()
const { currentNote, currentFile, newNote: createNewNote, todaysNote: createTodaysNote, vaultEvent } = useShell()
const { effective: theme, toggle: toggleTheme } = useTheme()
// A move made anywhere (this window, another, an agent) is followed: tabs, panes, URL (ADR-028 § 7).
const { notes, tree, isExpanded, setExpanded, expandTo } = useVaultTree(vault, (event) => {
  vaultEvent(vault.value, event)
  if (event.reason === 'sync') loadTargets()
  // Any change can leave Git pending, a snapshot run clears it (throttled).
  refreshSnapshot()
})
const rights = computed(() => vaultRights(current.value))
// Drag and drop (PRD-047 § 6, M3): writers who may move, with a mouse, at desktop width.
const finePointer = useMediaQuery('(pointer: fine)')
const { item: dragged, over, hover, leave, drop, autoscroll } = provideTreeDrag(vault, computed(() => rights.value.move && finePointer.value && !props.mobile), path => setExpanded(path, true))
const { pins } = usePins(vault)
const palette = usePalette()

const activeId = computed(() => currentNote.value?.vault === vault.value ? currentNote.value.id : null)
/** The shown attachment, else the shown HTML page (`/v/<vault>/p/…`, ADR-033). */
const activeFile = computed(() => {
  if (currentFile.value?.vault === vault.value) return currentFile.value.id
  const { page, vault: routeVault } = route.params
  return page && routeVault === vault.value ? [page].flat().join('/') : null
})
watch(() => activeId.value ?? activeFile.value, path => path && expandTo(path), { immediate: true })

const titleOf = (id: string) => notes.value.find(n => n.id === id)?.title ?? id.split('/').pop()!
const pinned = computed(() => pins.value.filter(id => notes.value.some(n => n.id === id)))
const tags = computed(() => vaultTags(notes.value).slice(0, 8))
const newNote = () => void createNewNote(vault.value)
const todaysNote = () => void createTodaysNote(vault.value)

// The sidebar is mounted per vault (layouts/default.vue): its vault never changes.
const { status: snapshot, label: snapshotLabel, refresh: refreshSnapshot } = useSnapshotStatus(vault.value)
const toast = useToast()
// Sync targets (card sync-4): writers and up see them (Q6a); the dot sums up Git and them.
const { targets, load } = useSyncTargets(vault.value)
const seesSync = computed(() => syncRights(current.value.role, !!current.value.server).see)
function loadTargets() {
  if (seesSync.value) void load()
}
onMounted(() => {
  loadTargets()
  refreshSnapshot()
})
// A phone's own vault has no Git: the row then sums up its targets only.
const gitSnapshot = computed(() => showsGit(session.value, current.value) ? snapshot.value : undefined)
const summary = computed(() => syncSummary(snapshotTone(gitSnapshot.value), seesSync.value ? targets.value ?? [] : []))
const summaryLabel = computed(() => summary.value.label === 'git'
  ? snapshotLabel.value
  : t(`sync.summary.${summary.value.label}`, summary.value.conflicts))

// Sync now (PRD-053 R2 a): the row is a button only while it shows Git's own state, Git
// snapshots are on and the user can write; else it links to Settings.
const syncNowShown = computed(() => syncNowOn(summary.value.label, gitSnapshot.value, rights.value.write))
const syncing = ref(false)
/** Seconds a 429 asked to wait, shown in the row for that long. */
const waitSeconds = ref(0)
let waitTimer: ReturnType<typeof setInterval> | undefined
function showWait(seconds: number) {
  waitSeconds.value = seconds
  clearInterval(waitTimer)
  waitTimer = setInterval(() => {
    waitSeconds.value -= 1
    if (waitSeconds.value <= 0) clearInterval(waitTimer)
  }, 1000)
}
onBeforeUnmount(() => clearInterval(waitTimer))
async function syncNow() {
  if (syncing.value) return
  syncing.value = true
  try {
    const res = await $fetch<{ snapshot: SnapshotStatus }>(vaultApi(vault.value, 'sync/snapshot'), { method: 'POST', body: {} })
    snapshot.value = res.snapshot
  }
  catch (error) {
    const refusal = snapshotRefusal(error)
    if (refusal.kind === 'wait') showWait(refusal.seconds)
    else toast.show(t('sync.snapshotFailed'), 'error')
  }
  finally {
    syncing.value = false
  }
}
</script>

<template>
  <nav :aria-label="t('sidebar.landmark')" class="sidebar">
    <div v-if="!props.mobile" class="sidebar-head">
      <ShellVaultSwitcher />
    </div>
    <div class="sidebar-scroll" @dragover="autoscroll">
      <div v-if="!props.mobile" class="sb-actions" data-testid="sb-actions">
        <ShellSidebarActions :read-only="readOnly" @search="palette.open('all')" @new-note="newNote" @today="todaysNote" />
      </div>
      <div class="sb-tree">
        <div v-if="pinned.length" class="sb-section" data-testid="sb-pinned">
          <div class="sb-label">
            {{ t('sidebar.pinned') }}
          </div>
          <NuxtLink v-for="id in pinned" :key="id" :to="notePath(vault, id)" class="sb-row">
            <span class="i-lucide-star icon" aria-hidden="true" />
            <ShellRowName :text="titleOf(id)" />
          </NuxtLink>
        </div>
        <div class="sb-section" data-testid="sb-notes">
          <!-- The header and the zone under the tree take a drop into the vault root (M3, Q4). -->
          <div
            class="sb-label"
            :class="{ 'drop-target': over === ROOT_ZONE }"
            @dragover="hover($event, ROOT_ZONE)"
            @dragleave="leave($event, ROOT_ZONE)"
            @drop="drop($event, ROOT_ZONE)"
          >
            <span>{{ t('sidebar.notes') }}</span>
            <FluffmindMenu v-if="rights.write" :label="t('tree.rootMenu')" align="end">
              <template #trigger>
                <FluffmindIconButton :label="t('tree.addToRoot')">
                  <span class="i-lucide-plus" aria-hidden="true" />
                </FluffmindIconButton>
              </template>
              <ShellRowMenuItems :vault="vault" kind="root" path="" :title="t('sidebar.notes')" />
            </FluffmindMenu>
          </div>
          <ul class="tree">
            <VaultTreeItem
              v-for="node in tree"
              :key="`${node.kind}:${node.path}`"
              :node="node"
              :vault="vault"
              :active-id="activeId"
              :active-file="activeFile"
              :is-expanded="isExpanded"
              :rights="rights"
              @toggle="path => setExpanded(path, !isExpanded(path))"
            />
          </ul>
          <div
            v-if="dragged"
            class="tree-drop-root caption"
            :class="{ 'drop-target': over === ROOT_ZONE }"
            data-testid="tree-drop-root"
            @dragover="hover($event, ROOT_ZONE)"
            @dragleave="leave($event, ROOT_ZONE)"
            @drop="drop($event, ROOT_ZONE)"
          >
            <span class="i-lucide-folder-input icon" aria-hidden="true" />
            {{ t('tree.vaultRoot') }}
          </div>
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
        <ShellSidebarActions :read-only="readOnly" @search="palette.open('all')" @new-note="newNote" @today="todaysNote" />
      </div>
      <div class="sidebar-head">
        <ShellVaultSwitcher />
      </div>
    </template>
    <div class="sidebar-foot">
      <!-- Recently deleted (card history-5): not on a remote server older than the version store. -->
      <NuxtLink v-if="hasHistory(current)" :to="`/v/${encodeURIComponent(vault)}/trash`" class="sb-row" :aria-current="route.path.endsWith('/trash') ? 'page' : undefined" data-testid="sb-trash">
        <span class="i-lucide-trash-2 icon" aria-hidden="true" />
        <span class="grow">{{ t('trash.title') }}</span>
      </NuxtLink>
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
      <button v-if="syncNowShown" type="button" class="sb-row sb-status sb-sync" :title="t('sidebar.syncNowTitle')" :aria-busy="syncing" :disabled="syncing" data-testid="snapshot-status" @click="syncNow">
        <span class="dot" :class="`dot-${summary.tone}`" aria-hidden="true" />
        <span class="grow caption" aria-live="polite">{{ waitSeconds > 0 ? t('sidebar.syncWait', { n: waitSeconds }) : summaryLabel }}</span>
        <span class="caption sb-sync-action">{{ t('sidebar.syncNow') }}</span>
      </button>
      <NuxtLink v-else-if="gitSnapshot || targets?.length" to="/settings/vault?tab=sync" class="sb-row sb-status" :title="gitSnapshot ? t('sidebar.snapshotStatus') : t('sidebar.syncStatus')" data-testid="snapshot-status">
        <span class="dot" :class="`dot-${summary.tone}`" aria-hidden="true" />
        <span class="grow caption" aria-live="polite">{{ summaryLabel }}</span>
      </NuxtLink>
    </div>
  </nav>
</template>
