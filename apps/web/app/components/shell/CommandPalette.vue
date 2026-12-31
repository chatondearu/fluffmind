<script setup lang="ts">
import { useToast } from '@fluffmind/design-system/src/components'
import { DialogContent, DialogOverlay, DialogPortal, DialogRoot, DialogTitle } from 'reka-ui'
import { useI18n } from 'vue-i18n'

import { cachedAttachments } from '../../composables/useAttachments'
import { MOD, recentNotes } from '../../composables/useShell'
import { endSession } from '../../composables/useVaults'
import { hasHistory } from '../../utils/history'
import { slugifyNoteId } from '../../utils/note-document'
import { showsGit } from '../../utils/platform'
import { availableCommands, folderPaths, groupKey, paletteItems, type CommandId, type PaletteItem, type SearchHit } from '../../utils/palette'
import { statusKey } from '../../utils/remotes'
import { isBoard, vaultTags } from '../../utils/shell'
import { snapshotRefusal } from '../../utils/snapshot-error'
import { templatesOf, type Template } from '../../utils/templates'

// The command palette, quick switcher, vault switcher and `[[` link picker (PRD-044 UI-4,
// prototype openPalette): a combobox over a listbox in a modal dialog. Below 768px it is a
// bottom sheet with the input under the results ("mobile tout en bas", owner 2026-12-07).
// Mounted per vault (layouts/default.vue).
const { t } = useI18n()
const toast = useToast()
const { request, open, close } = usePalette()
const shell = useShell()
const { vaultId: vault, vaults, current, readOnly, lockable, team, admin, canAddVault, android, session } = useVaults()
const history = useHistoryPanel()
const { toggle: toggleTheme } = useTheme()
const { data } = useVaultNotes(vault)
const { status: snapshot, label: snapshotLabel } = useSnapshotStatus(vault.value)

const mode = computed(() => request.value?.mode ?? 'all')
const query = ref('')
const sel = ref(0)
const hits = ref<SearchHit[]>([])
const input = ref<HTMLInputElement | null>(null)
/** A pick handed the focus to its requester: no focus back to the opener. */
let handOff = false

/** `template` mode's list (PRD-049), fetched each time it opens. */
const templates = ref<Template[]>([])
const templatesState = ref<'loading' | 'ready' | 'tooOld' | 'failed'>('loading')

async function loadTemplates(asked: object) {
  templates.value = []
  templatesState.value = 'loading'
  try {
    const found = await $fetch<{ templates: { path: string }[] }>(templatesApi(vault.value))
    if (asked !== request.value) return
    templates.value = templatesOf(found.templates)
    templatesState.value = 'ready'
  }
  catch (error) {
    if (asked !== request.value) return
    // An older remote server has no such route: its gate answers 403, or the route 404.
    const code = (error as { statusCode?: number }).statusCode
    templatesState.value = current.value.server && (code === 403 || code === 404) ? 'tooOld' : 'failed'
  }
}

const COMMANDS = computed<Record<CommandId, { label: string, icon: string, hint?: string }>>(() => ({
  newNote: { label: t('palette.command.newNote'), icon: 'i-lucide-plus' },
  today: { label: t('palette.command.today'), icon: 'i-lucide-calendar' },
  toggleMarkdown: { label: t('palette.command.toggleMarkdown'), icon: 'i-lucide-code', hint: `${MOD}⇧M` },
  history: { label: t('palette.command.history'), icon: 'i-lucide-history' },
  trash: { label: t('palette.command.trash'), icon: 'i-lucide-trash-2' },
  graph: { label: t('palette.command.graph'), icon: 'i-lucide-git-fork' },
  switchVault: { label: t('palette.command.switchVault'), icon: 'i-lucide-folder' },
  toggleTheme: { label: t('palette.command.toggleTheme'), icon: 'i-lucide-moon' },
  toggleRail: { label: t('palette.command.toggleRail'), icon: 'i-lucide-panel-right' },
  openRight: { label: t('palette.command.openRight'), icon: 'i-lucide-columns-2' },
  snapshot: { label: t('palette.command.snapshot'), icon: 'i-lucide-git-commit-horizontal' },
  settings: { label: t('palette.command.settings'), icon: 'i-lucide-settings-2' },
  addVault: { label: t('palette.command.addVault'), icon: 'i-lucide-plus' },
  lock: { label: t('palette.command.lock'), icon: 'i-lucide-lock' },
  invite: { label: t('palette.command.invite'), icon: 'i-lucide-users' },
}))
const commands = computed(() => availableCommands({
  readOnly: readOnly.value,
  lockable: lockable.value,
  team: team.value,
  admin: admin.value,
  canAddVault: canAddVault.value,
  history: !!shell.currentNote.value && hasHistory(current.value),
  trash: hasHistory(current.value),
  git: showsGit(session.value, current.value),
}).map(id => ({ id, ...COMMANDS.value[id] })))

const notes = computed(() => data.value?.notes ?? [])
// Read when the palette opens: the notes shown since are on the page anyway.
const recent = ref<string[]>([])
const items = computed(() => paletteItems({
  mode: mode.value,
  query: query.value,
  notes: notes.value.map(n => ({ id: n.id, title: n.title, board: isBoard(n) })),
  hits: hits.value,
  recent: recent.value,
  tags: vaultTags(notes.value),
  commands: commands.value,
  vaults: vaults.value,
  templates: templates.value,
  // Only a requester that can link a file (`[[` in a line) gets them, never a note link block.
  attachments: request.value?.onPickFile ? cachedAttachments(vault.value) : undefined,
  near: request.value?.near,
  // Move to… (PRD-047): within the content roots when the vault has some; the first is "Vault root" (Q4).
  ...(mode.value === 'folder'
    ? {
        // A folder holding only files (`archive/attachments`) is a target too, as in the tree (MR2).
        folders: folderPaths([...notes.value.map(n => n.id), ...(cachedAttachments(vault.value) ?? []).map(a => a.path)], data.value?.folders),
        moving: request.value?.moving,
        roots: current.value.roots,
        rootLabel: t('tree.vaultRoot'),
      }
    : {}),
}))

const GROUPS = computed(() => ({
  recent: t('palette.group.recent'),
  notes: t('palette.group.notes'),
  attachments: t('palette.group.attachments'),
  tags: t('palette.group.tags'),
  commands: t('palette.group.commands'),
  create: t('palette.group.create'),
  vaults: t('palette.group.vaults'),
  folders: t('palette.group.folders'),
  templates: t('palette.group.templates'),
}))
/** What `template` mode says instead of rows; '' = the usual "No results". */
const templatesMessage = computed(() => {
  if (mode.value !== 'template') return ''
  if (templatesState.value === 'loading') return t('palette.templates.loading')
  if (templatesState.value === 'tooOld') return t('palette.templates.tooOld')
  if (templatesState.value === 'failed') return t('palette.templates.failed')
  return templates.value.length ? '' : t('palette.templates.empty', { folder: current.value.templates ?? 'templates' })
})
const title = computed(() => ({
  all: t('palette.title.all'),
  notes: t('palette.title.notes'),
  link: t('palette.title.link'),
  vaults: t('palette.title.vaults'),
  folder: t('palette.title.folder', { name: request.value?.moving?.path.split('/').pop() ?? '' }),
  template: t(request.value?.insert ? 'palette.title.insertTemplate' : 'palette.title.template'),
  file: t('palette.title.file'),
})[mode.value])
const placeholder = computed(() => mode.value === 'all' ? t('palette.placeholder') : title.value)
// With remote servers (RS5) the vaults sit under "This computer" and one heading per server.
const remote = computed(() => vaults.value.some(v => v.server))
function heading(item: PaletteItem) {
  if (item.kind !== 'vault' || !remote.value) return GROUPS.value[item.group]
  return item.server ? item.server.name : t(android.value ? 'phone.remotes.thisComputer' : 'remotes.thisComputer')
}

function label(item: PaletteItem) {
  if (item.kind === 'tag') return `#${item.tag}`
  if (item.kind === 'create') return t('palette.create', { title: item.title })
  return item.label
}
function hint(item: PaletteItem) {
  switch (item.kind) {
    case 'note': return item.snippet ?? `${item.id}.md`
    case 'attachment':
    case 'template': return item.path
    case 'tag': return t('palette.tagCount', { n: item.count }, item.count)
    case 'command': return item.hint ?? ''
    case 'vault':
      if (item.vault === vault.value) return t('palette.current')
      return item.server && item.status !== 'online' ? t(statusKey(item.status)) : ''
    default: return ''
  }
}
function icon(item: PaletteItem) {
  switch (item.kind) {
    case 'note': return item.board ? 'i-lucide-square-kanban' : 'i-lucide-file'
    case 'attachment': return /\.pdf$/i.test(item.path) ? 'i-lucide-file-text' : 'i-lucide-image'
    case 'tag': return 'i-lucide-tag'
    case 'command': return item.icon
    case 'create': return 'i-lucide-plus'
    case 'vault': return 'i-lucide-folder'
    case 'folder': return item.root ? 'i-lucide-house' : 'i-lucide-folder'
    case 'template': return 'i-lucide-layout-template'
  }
  return ''
}

// A new request (another mode) starts over: empty query, first row.
watch(request, (r) => {
  if (!r) return
  query.value = ''
  sel.value = 0
  recent.value = recentNotes(vault.value)
  if (r.mode === 'template') void loadTemplates(r)
  nextTick(() => input.value?.focus())
})

// Body matches come from the server (`GET /api/search`); a later query wins.
let searching: Promise<void> | null = null
let seq = 0
watch([query, mode], ([q]) => {
  sel.value = 0
  hits.value = []
  const term = q.trim()
  const n = ++seq
  if (!request.value || mode.value === 'vaults' || mode.value === 'folder' || mode.value === 'template' || mode.value === 'file' || !term || term.startsWith('>')) {
    searching = null
    return
  }
  searching = $fetch<SearchHit[]>(vaultApi(vault.value, `search?q=${encodeURIComponent(term)}&limit=20`))
    .then((found) => {
      if (n === seq) hits.value = found
    }, () => {})
})
watch(items, (list) => {
  sel.value = Math.min(sel.value, Math.max(0, list.length - 1))
})

const optionId = (i: number) => `palette-option-${i}`
const active = computed(() => items.value.length ? optionId(sel.value) : undefined)
watch(sel, i => nextTick(() => document.getElementById(optionId(i))?.scrollIntoView({ block: 'nearest' })))

async function snapshotNow() {
  try {
    const res = await $fetch<{ snapshot: SnapshotStatus }>(vaultApi(vault.value, 'sync/snapshot'), { method: 'POST', body: {} })
    snapshot.value = res.snapshot
    toast.show(snapshotLabel.value)
  }
  catch (error) {
    const refusal = snapshotRefusal(error)
    if (refusal.kind === 'wait') toast.show(t('sidebar.syncWait', { n: refusal.seconds }))
    else toast.show(t('sync.snapshotFailed'), 'error')
  }
}

function run(id: CommandId) {
  const v = vault.value
  // These two stay open, in another mode.
  if (id === 'switchVault') return open('vaults')
  if (id === 'openRight') return open('notes', { onPick: note => shell.openSplit(v, note) })
  close(true)
  switch (id) {
    case 'newNote': return void shell.newNote(v)
    case 'today': return void shell.todaysNote(v)
    case 'toggleMarkdown': return shell.toggleMarkdown()
    case 'history': {
      const note = shell.currentNote.value
      if (!note) return
      return history.open(note.vault, note.id, notes.value.find(n => n.id === note.id)?.title ?? note.id)
    }
    case 'trash': return void navigateTo(`/v/${encodeURIComponent(v)}/trash`)
    case 'graph': return void navigateTo(`/v/${encodeURIComponent(v)}/graph`)
    case 'toggleTheme': return toggleTheme()
    case 'toggleRail': return shell.toggleRail()
    case 'snapshot': return void snapshotNow()
    case 'settings': return void navigateTo('/settings/appearance')
    case 'addVault': return void navigateTo('/onboarding')
    case 'lock': return void endSession()
    // Settings → Team with its Invite people dialog open (UI-9).
    case 'invite': return void navigateTo('/settings/team?invite=1')
  }
}

/** `split`: ⌘↵ / ⌘-click opens a note to the right. */
async function pick(i: number, split = false) {
  const item = items.value[i]
  if (!item) return
  const v = vault.value
  if (item.kind === 'command') return run(item.command)
  const onPick = request.value?.onPick
  const onPickFile = request.value?.onPickFile
  const insert = request.value?.insert
  close(true)
  if (item.kind === 'note') {
    // The requester (the editor) puts the focus back itself, after the link.
    handOff = !!onPick
    if (onPick) return onPick(item.id)
    return split ? shell.openSplit(v, item.id) : void shell.go(v, item.id)
  }
  // Only a line's link picker and `/embed` list files; the requester writes the line.
  if (item.kind === 'attachment') {
    handOff = !!onPickFile
    return onPickFile?.(item.path)
  }
  // Move to…: the requester moves the item there.
  if (item.kind === 'folder') return onPick?.(item.path)
  // New note from template…: the requester creates the note and opens it; `/template`: the
  // editor focuses the end of the inserted blocks itself.
  if (item.kind === 'template') {
    handOff = !!insert
    return onPick?.(item.path)
  }
  if (item.kind === 'create') return void shell.createNote(v, slugifyNoteId(item.title), `# ${item.title}\n\n`)
  if (item.kind === 'tag') return void navigateTo(`/v/${encodeURIComponent(v)}/tag/${encodeURIComponent(item.tag)}`)
  if (item.kind === 'vault') return void navigateTo(`/v/${encodeURIComponent(item.vault)}`)
}

async function onKeydown(event: KeyboardEvent) {
  const last = items.value.length - 1
  if (event.key === 'ArrowDown') {
    event.preventDefault()
    sel.value = Math.min(sel.value + 1, last)
  }
  else if (event.key === 'ArrowUp') {
    event.preventDefault()
    sel.value = Math.max(sel.value - 1, 0)
  }
  else if (event.key === 'Enter' && !event.isComposing) {
    event.preventDefault()
    const split = event.metaKey || event.ctrlKey
    // A body match may still be on its way: pick from the answer to what was typed.
    if (searching) await searching
    void pick(sel.value, split)
  }
}

function onOpenChange(isOpen: boolean) {
  if (!isOpen) close()
}

function onCloseAutoFocus(event: Event) {
  if (handOff) event.preventDefault()
  handOff = false
}

// A request still open when the vault's palette goes (another vault) is cancelled.
onBeforeUnmount(() => {
  if (request.value) close()
})
</script>

<template>
  <DialogRoot :open="!!request" @update:open="onOpenChange">
    <DialogPortal>
      <DialogOverlay class="scrim palette-scrim" />
      <DialogContent class="palette" :aria-describedby="undefined" @open-auto-focus.prevent="input?.focus()" @close-auto-focus="onCloseAutoFocus">
        <DialogTitle class="sr-only">
          {{ title }}
        </DialogTitle>
        <div class="palette-input">
          <span class="i-lucide-search icon" aria-hidden="true" />
          <input
            ref="input"
            v-model="query"
            role="combobox"
            aria-expanded="true"
            aria-controls="palette-list"
            aria-autocomplete="list"
            :aria-activedescendant="active"
            :aria-label="placeholder"
            :placeholder="placeholder"
            autocomplete="off"
            spellcheck="false"
            @keydown="onKeydown"
          >
          <kbd>{{ t('palette.keys.esc') }}</kbd>
        </div>
        <ul id="palette-list" class="palette-list" role="listbox" :aria-label="t('palette.results')">
          <template v-for="(item, i) in items" :key="`${item.group}:${i}`">
            <li v-if="i === 0 || groupKey(items[i - 1]!) !== groupKey(item)" class="group" role="presentation">
              {{ heading(item) }}
            </li>
            <li
              :id="optionId(i)"
              role="option"
              :aria-selected="i === sel"
              @click="pick(i, $event.metaKey || $event.ctrlKey)"
              @mousemove="sel = i"
            >
              <span :class="icon(item)" class="icon" aria-hidden="true" />
              <span class="grow">{{ label(item) }}</span>
              <span class="caption hint">{{ hint(item) }}</span>
            </li>
          </template>
          <li v-if="!items.length && templatesMessage" class="palette-empty" role="presentation">
            <p>{{ templatesMessage }}</p>
            <p v-if="templatesState === 'ready'" class="caption">
              {{ t('palette.templates.hint') }}
            </p>
          </li>
          <li v-else-if="!items.length" class="group" role="presentation">
            {{ t('palette.noResults') }}
          </li>
        </ul>
        <div class="palette-foot">
          <span><kbd>↑</kbd><kbd>↓</kbd> {{ t('palette.keys.navigate') }}</span>
          <span><kbd>↵</kbd> {{ t('palette.keys.open') }}</span>
          <span v-if="mode === 'all' || mode === 'notes'"><kbd>{{ `${MOD}↵` }}</kbd> {{ t('palette.keys.openRight') }}</span>
        </div>
        <div class="sr-only" aria-live="polite" aria-atomic="true">
          {{ !items.length && templatesMessage ? templatesMessage : t('palette.count', { n: items.length }, items.length) }}
        </div>
      </DialogContent>
    </DialogPortal>
  </DialogRoot>
</template>
