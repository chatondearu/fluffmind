<script setup lang="ts">
import { FluffmindIconButton, FluffmindSegmentedControl } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { isBoard } from '../../utils/shell'
import { MOD } from '../../composables/useShell'

// Desktop: the top bar (sidebar toggle, tabs, save state, Rendered | Markdown, split, the
// rail toggle, note ⋯). Mobile: the bottom bar (☰, Rendered | Markdown, note ⋯), near the
// thumbs; no tabs and no split there.
const props = defineProps<{ mobile: boolean }>()

const { t } = useI18n()
const { state, currentNote, tabsOf, closeTabAt, onNoteClick, openSplit, closeSplit, toggleSidebar, toggleRail } = useShell()
const { vaultId: vault, readOnly } = useVaults()
const { data } = useVaultNotes(vault)
const notes = computed(() => data.value?.notes ?? [])
const mode = useViewMode(vault)
const saveState = useSaveState()
// The left pane's editor, when it takes files (ADR-026): its picker.
const attach = useAttachTarget()

const note = computed(() => currentNote.value && notes.value.find(n => n.id === currentNote.value!.id))
const tabs = computed(() => tabsOf(vault.value))
const titleOf = (id: string) => notes.value.find(n => n.id === id)?.title ?? id.split('/').pop()!
const sidebarLabel = computed(() => t('shell.sidebarToggle', { shortcut: `${MOD}\\` }))
const viewOptions = computed(() => [
  { value: 'rendered', label: note.value && isBoard(note.value) ? t('notePage.view.board') : t('notePage.view.rendered') },
  { value: 'markdown', label: t('notePage.view.markdown'), icon: 'i-lucide-code' },
])
const save = computed(() => note.value && saveState.value?.vault === vault.value && saveState.value.id === note.value.id ? saveState.value.status : 'saved')

function setMode(value: string) {
  mode.value = value === 'markdown' ? 'markdown' : 'rendered'
}

function toggleSplit() {
  if (state.value.split) return closeSplit()
  const left = currentNote.value?.id
  const other = tabs.value.list.find(id => id !== left) ?? notes.value.find(n => n.id !== left)?.id
  if (other) openSplit(vault.value, other)
}

function openDrawer() {
  state.value.drawerOpen = true
}
</script>

<template>
  <div v-if="props.mobile" class="bottombar">
    <FluffmindIconButton
      id="drawer-toggle"
      size="lg"
      :label="t('shell.openSidebar')"
      :aria-expanded="state.drawerOpen"
      @click="openDrawer"
    >
      <span class="i-lucide-menu" aria-hidden="true" />
    </FluffmindIconButton>
    <div class="topbar-actions">
      <FluffmindSegmentedControl
        v-if="note"
        :model-value="mode"
        :options="viewOptions"
        :label="t('notePage.view.label')"
        @update:model-value="setMode"
      />
      <ShellNoteMenu
        v-if="note"
        :id="note.id"
        size="lg"
        :vault="vault"
        :title="note.title"
        :label="t('shell.noteActions')"
        :read-only="readOnly"
        :attach="readOnly ? null : attach"
      />
    </div>
  </div>
  <header v-else class="topbar">
    <FluffmindIconButton :label="sidebarLabel" :aria-pressed="!state.sidebarHidden" @click="toggleSidebar">
      <span class="i-lucide-panel-left" aria-hidden="true" />
    </FluffmindIconButton>
    <nav class="tabs" :aria-label="t('shell.openNotes')">
      <div
        v-for="(id, i) in tabs.list"
        :key="id"
        class="tab"
        :class="{ active: currentNote?.id === id }"
      >
        <NuxtLink
          :to="notePath(vault, id)"
          class="tab-link"
          :aria-current="currentNote?.id === id ? 'page' : undefined"
          @click="onNoteClick($event, vault, id)"
        >
          {{ titleOf(id) }}
        </NuxtLink>
        <FluffmindIconButton size="sm" :label="t('shell.closeTab', { title: titleOf(id) })" @click="closeTabAt(vault, i)">
          <span class="i-lucide-x" aria-hidden="true" />
        </FluffmindIconButton>
      </div>
    </nav>
    <div class="topbar-actions">
      <template v-if="note">
        <!-- Text and a dot, never the colour alone; errors are announced by the note (role="alert"). -->
        <span class="save-state" data-testid="save-state">
          <span class="dot" :class="{ 'dot-ok': save === 'saved', 'dot-warn': save === 'saving', 'dot-error': save === 'error' || save === 'offline' }" aria-hidden="true" />{{ save === 'saving' ? t('notePage.saving') : save === 'error' ? t('notePage.saveError') : save === 'offline' ? t('notePage.offline') : t('notePage.saved') }}
        </span>
        <FluffmindSegmentedControl
          :model-value="mode"
          :options="viewOptions"
          :label="t('notePage.view.label')"
          @update:model-value="setMode"
        />
      </template>
      <FluffmindIconButton
        v-if="note && attach && !readOnly"
        :label="t('shell.attachFile')"
        data-testid="attach-file"
        @click="attach()"
      >
        <span class="i-lucide-paperclip" aria-hidden="true" />
      </FluffmindIconButton>
      <FluffmindIconButton
        v-if="note && !isBoard(note)"
        :label="t('shell.splitView')"
        :aria-pressed="!!state.split"
        @click="toggleSplit"
      >
        <span class="i-lucide-columns-2" aria-hidden="true" />
      </FluffmindIconButton>
      <FluffmindIconButton
        v-if="note && !isBoard(note)"
        class="rail-toggle"
        :label="t('notePage.rail.toggle')"
        :aria-pressed="!state.railHidden"
        @click="toggleRail"
      >
        <span class="i-lucide-panel-right" aria-hidden="true" />
      </FluffmindIconButton>
      <ShellNoteMenu
        v-if="note"
        :id="note.id"
        :vault="vault"
        :title="note.title"
        :label="t('shell.noteActions')"
        :read-only="readOnly"
      />
    </div>
  </header>
</template>
