import { useToast } from '@fluffmind/design-system/src/components'
import type { MaybeRefOrGetter } from 'vue'
import { useI18n } from 'vue-i18n'

import { openDailyNote } from '../utils/daily-note'
import { slugifyNoteId } from '../utils/note-document'
import { pushRecent } from '../utils/palette'
import { refusedMessage } from '../utils/remotes'
import { leaveRightPane } from './useLeaveGuard'
import { closeTab, openTab, renameTab, type Tabs } from '../utils/shell'
import { notesOf, refreshVaultNotes } from './useVaultTree'

// App shell state (PRD-044 UI-3): sidebar, drawer, tabs (localStorage per vault, decision 5),
// the split pane, the last note per vault, and the note dialogs the menus open.

interface NoteRef { vault: string, id: string }

function read<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key)
    return raw ? JSON.parse(raw) as T : fallback
  }
  catch {
    return fallback
  }
}

function write(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value))
  }
  catch {
    // Private mode or full storage: the shell still works, it just forgets.
  }
}

const tabsKey = (vault: string) => `fluffmind-tabs:${vault}`
const lastNoteKey = (vault: string) => `fluffmind-last-note:${vault}`
const recentKey = (vault: string) => `fluffmind-recent:${vault}`
const LAST_VAULT_KEY = 'fluffmind-last-vault'

/** The vault's recently shown notes, most recent first (the palette's "Recent"). */
export function recentNotes(vault: string): string[] {
  return read<string[]>(recentKey(vault), [])
}

export function lastNote(vault: string): string | null {
  return read<string | null>(lastNoteKey(vault), null)
}

export function lastVault(): string | null {
  return read<string | null>(LAST_VAULT_KEY, null)
}

/** The view's title: the document title (announced on route changes) and the mobile title. */
export function useViewTitle(title: MaybeRefOrGetter<string>) {
  const shown = useState('view-title', () => '')
  useHead({ title: () => toValue(title) })
  watchEffect(() => {
    shown.value = toValue(title)
  })
}

export const MOD =import.meta.client && /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘' : 'Ctrl+'

export function useShell() {
  const { t } = useI18n()
  const route = useRoute()
  const toast = useToast()
  const state = useState('shell', () => ({
    sidebarHidden: false,
    drawerOpen: false,
    /** The note in the right pane, in `splitVault`. */
    split: null as string | null,
    splitVault: null as string | null,
    /** The next note shown opens a new tab (⌘/Ctrl-click, "Open in new tab"). */
    newTab: false,
    /** The "Linked notes" rail is hidden ("Toggle linked notes panel"). */
    railHidden: false,
    renaming: null as NoteRef | null,
    deleting: null as (NoteRef & { title: string }) | null,
  }))
  const allTabs = useState<Record<string, Tabs>>('shell-tabs', () => ({}))
  const viewMode = (vault: string) => useViewMode(vault)

  /** The note of the left pane (the route's), or null off a note page. */
  const currentNote = computed<NoteRef | null>(() => {
    const { vault, slug } = route.params
    if (!route.path.startsWith('/v/') || typeof vault !== 'string' || !slug) return null
    return { vault, id: Array.isArray(slug) ? slug.join('/') : String(slug) }
  })

  function tabsOf(vault: string): Tabs {
    if (!allTabs.value[vault]) allTabs.value[vault] = read<Tabs>(tabsKey(vault), { list: [], active: 0 })
    return allTabs.value[vault]
  }

  function setTabs(vault: string, tabs: Tabs) {
    allTabs.value[vault] = tabs
    write(tabsKey(vault), tabs)
  }

  /** The route shows a note: its tab, the vault's last note, and no copy of it on the right. */
  function noteShown(vault: string, id: string) {
    setTabs(vault, openTab(tabsOf(vault), id, state.value.newTab))
    state.value.newTab = false
    write(lastNoteKey(vault), id)
    write(recentKey(vault), pushRecent(recentNotes(vault), id))
    write(LAST_VAULT_KEY, vault)
    if (state.value.split === id && state.value.splitVault === vault) void closeSplit()
  }

  function go(vault: string, id: string, newTab = false) {
    state.value.newTab = newTab
    return navigateTo(notePath(vault, id))
  }

  async function closeTabAt(vault: string, i: number) {
    const wasActive = tabsOf(vault).active === i && currentNote.value?.vault === vault
    const next = closeTab(tabsOf(vault), i)
    setTabs(vault, next)
    if (!wasActive) return
    const id = next.list[next.active]
    await navigateTo(id ? notePath(vault, id) : `/v/${encodeURIComponent(vault)}`)
  }

  async function openSplit(vault: string, id: string) {
    const left = currentNote.value
    // Two editors on one file would overwrite each other.
    if (left && left.vault === vault && left.id === id) {
      toast.show(t('shell.alreadyOpen'))
      return
    }
    if (!left) return go(vault, id)
    if (state.value.split === id && state.value.splitVault === vault) return
    // The note it replaces may hold edits not on disk (a refused save): its editor asks first.
    if (!await leaveRightPane()) return
    state.value.split = id
    state.value.splitVault = vault
  }

  function dropSplit() {
    state.value.split = null
    state.value.splitVault = null
  }

  async function closeSplit() {
    if (await leaveRightPane()) dropSplit()
  }

  /**
   * A click on a note link: `Alt` (or a link in the right pane) opens it on the right,
   * `⌘`/`Ctrl` in a new tab; a plain click is left to the link.
   */
  function onNoteClick(event: MouseEvent, vault: string, id: string, pane = 0) {
    if (event.button !== 0 || event.shiftKey) return
    if (event.altKey || pane === 1) {
      event.preventDefault()
      openSplit(vault, id)
    }
    else if (event.metaKey || event.ctrlKey) {
      event.preventDefault()
      void go(vault, id, true)
    }
  }

  /** "Show Markdown": the vault's notes in Markdown mode (UI-5, remembered), this one shown. */
  function showMarkdown(vault: string, id: string) {
    viewMode(vault).value = 'markdown'
    const onScreen = (currentNote.value?.vault === vault && currentNote.value.id === id)
      || (state.value.splitVault === vault && state.value.split === id)
    if (!onScreen) void go(vault, id)
  }

  /** `⌘⇧M`, "Toggle Markdown / Rendered": the current vault between the two modes. */
  function toggleMarkdown() {
    const note = currentNote.value
    if (!note) return
    const mode = viewMode(note.vault)
    mode.value = mode.value === 'markdown' ? 'rendered' : 'markdown'
  }

  function copyLink(id: string) {
    const text = `[[${id}]]`
    void toast.copy(text, t('common.copied', { value: text }), t('common.copyFailed'))
  }

  /** Creates `id` with a `# heading` (an existing note just opens), then shows it. */
  async function createNote(vault: string, id: string, content = `# ${id.split('/').pop()}\n\n`) {
    try {
      await $fetch(vaultApi(vault, 'notes'), { method: 'POST', body: { id, content } })
    }
    catch (error) {
      if ((error as { statusCode?: number }).statusCode !== 409) {
        toast.show(refusedMessage(error, t) ?? t('sidebar.actionFailed'), 'error')
        return
      }
    }
    await refreshVaultNotes(vault)
    await go(vault, id)
  }

  /** "New note": `untitled`, `untitled-2`, … */
  function newNote(vault: string) {
    const base = slugifyNoteId(t('note.untitled'))
    const ids = new Set(notesOf(vault).map(n => n.id))
    let id = base
    for (let i = 2; ids.has(id); i++) id = `${base}-${i}`
    return createNote(vault, id, `# ${t('note.untitled')}\n\n`)
  }

  /**
   * "Today's note" (PRD-044 decision 7): from the vault's Foam template when it has one, else
   * `journal/YYYY-MM-DD` with the journal tag; an existing one just opens.
   */
  async function todaysNote(vault: string) {
    try {
      const { id } = await openDailyNote({
        template: () => $fetch<{ template: string | null }>(vaultApi(vault, 'daily-template')).then(r => r.template),
        create: (id, content) => $fetch(vaultApi(vault, 'notes'), { method: 'POST', body: { id, content } }).then(() => true, (error) => {
          if ((error as { statusCode?: number }).statusCode === 409) return false
          throw error
        }),
      }, new Date())
      await refreshVaultNotes(vault)
      await go(vault, id)
    }
    catch (error) {
      toast.show(refusedMessage(error, t) ?? t('sidebar.actionFailed'), 'error')
    }
  }

  /** A note moved (`to`) or went away (`null`): tabs, panes and the URL follow. */
  async function noteMoved(vault: string, from: string, to: string | null) {
    setTabs(vault, renameTab(tabsOf(vault), from, to))
    if (state.value.splitVault === vault && state.value.split === from) {
      if (to) state.value.split = to
      // Deleted: nothing left to save.
      else dropSplit()
    }
    await refreshVaultNotes(vault)
    const left = currentNote.value
    if (left?.vault !== vault || left.id !== from) return
    if (to) return navigateTo(notePath(vault, to), { replace: true })
    const tabs = tabsOf(vault)
    const next = tabs.list[tabs.active]
    return navigateTo(next ? notePath(vault, next) : `/v/${encodeURIComponent(vault)}`, { replace: true })
  }

  return {
    state,
    currentNote,
    tabsOf,
    noteShown,
    closeTabAt,
    openSplit,
    closeSplit,
    onNoteClick,
    go,
    showMarkdown,
    toggleMarkdown,
    copyLink,
    createNote,
    newNote,
    todaysNote,
    noteMoved,
    toggleSidebar: () => { state.value.sidebarHidden = !state.value.sidebarHidden },
    toggleRail: () => { state.value.railHidden = !state.value.railHidden },
  }
}
