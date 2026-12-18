import { useToast } from '@fluffmind/design-system/src/components'
import type { MaybeRefOrGetter } from 'vue'
import { useI18n } from 'vue-i18n'

import { fromTemplate, openDailyNote } from '../utils/daily-note'
import { expandTemplate } from '../utils/templates'
import { slugifyNoteId } from '../utils/note-document'
import { parentFolder, pushRecent } from '../utils/palette'
import { refusedMessage } from '../utils/remotes'
import { refreshAttachments } from './useAttachments'
import { leaveRightPane } from './useLeaveGuard'
import { flushVault, noteChanged, vaultChanged } from './useOpenNotes'
import { refreshPages } from './usePages'
import { vaultInfo } from './useVaults'
import type { VaultInvalidateClientEvent } from './useVaultInvalidate'
import { closeTab, movedTo, moveTabs, movesWith, openTab, type Tabs } from '../utils/shell'
import { moveSummary, NARROW_QUERY, refusal, splitOpens, type LinksReport } from '../utils/tree-menu'
import { moveExpanded, notesOf, refreshVaultNotes, setFolderExpanded } from './useVaultTree'

// App shell state (PRD-044 UI-3): sidebar, drawer, tabs (localStorage per vault, decision 5),
// the split pane, the last note per vault, and the note and folder dialogs the menus open.

/** A note, a folder (`folder`, `id` its path) or an attachment file (`file`, `id` its path), of a vault. */
interface NoteRef { vault: string, id: string, folder?: boolean, file?: boolean }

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

/** The pending "Move anyway?" answer (one at a time). */
let moveAnswer: ((go: boolean) => void) | null = null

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
  const { t, locale } = useI18n()
  const route = useRoute()
  const toast = useToast()
  const state = useState('shell', () => ({
    sidebarHidden: false,
    drawerOpen: false,
    /** The note id or attachment path (`splitKind`) in the right pane, in `splitVault`. */
    split: null as string | null,
    splitVault: null as string | null,
    /** What the right pane shows: a note, or an attachment file in the media viewer (media-6). */
    splitKind: 'note' as 'note' | 'file',
    /** The next note shown opens a new tab (⌘/Ctrl-click, "Open in new tab"). */
    newTab: false,
    /** The "Linked notes" rail is hidden ("Toggle linked notes panel"). */
    railHidden: false,
    renaming: null as NoteRef | null,
    deleting: null as (NoteRef & { title: string }) | null,
    /** "New folder here": the folder it goes in ('' = the vault root). */
    creatingFolder: null as { vault: string, parent: string } | null,
    /** A move waits for "Move anyway?" (`askMove`). */
    askingMove: false,
  }))
  const palette = usePalette()
  const allTabs = useState<Record<string, Tabs>>('shell-tabs', () => ({}))
  const viewMode = (vault: string) => useViewMode(vault)

  /** The note of the left pane (the route's), or null off a note page. */
  const currentNote = computed<NoteRef | null>(() => {
    const { vault, slug } = route.params
    if (!route.path.startsWith('/v/') || typeof vault !== 'string' || !slug) return null
    return { vault, id: Array.isArray(slug) ? slug.join('/') : String(slug) }
  })

  /** The attachment the media page shows (`/v/<vault>/f/<path>`, card media-5), or null. */
  const currentFile = computed<NoteRef | null>(() => {
    const { vault, path } = route.params
    if (!route.path.startsWith('/v/') || typeof vault !== 'string' || !path) return null
    return { vault, id: Array.isArray(path) ? path.join('/') : String(path), file: true }
  })

  /**
   * A file or folder moved to `to` or went away (`null`): the media or HTML page showing a file
   * in it follows to the new path, or goes to the vault home with the file's folder open.
   */
  async function fileMoved(vault: string, from: string, to: string | null, folder: boolean) {
    void splitMoved(vault, from, to, folder, 'file')
    const { page } = route.params
    const html = route.path.startsWith('/v/') && !!page
    const shown = html
      ? { vault: route.params.vault, id: Array.isArray(page) ? page.join('/') : String(page) }
      : currentFile.value
    if (shown?.vault !== vault || !movesWith(shown.id, from, folder)) return
    if (to !== null) {
      const next = movedTo(shown.id, from, to)
      // The new path must be listed before the page looks for it, else "File not found".
      if (html) {
        const at = route.path
        await refreshPages(vault)
        // The user left, or the other call (answer and event) already followed.
        if (route.path !== at) return
      }
      return navigateTo(html ? htmlPagePath(vault, next) : filePath(vault, next), { replace: true })
    }
    const parent = parentFolder(shown.id)
    if (parent) setFolderExpanded(vault, parent, true)
    return navigateTo(`/v/${encodeURIComponent(vault)}`, { replace: true })
  }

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
    if (splitShows(vault, id, 'note')) void closeSplit()
  }

  function splitShows(vault: string, id: string, kind: 'note' | 'file') {
    return state.value.split === id && state.value.splitVault === vault && state.value.splitKind === kind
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

  /** Opens note `id`, or attachment `id` (`file`), in the right pane next to the left pane's note. */
  async function openSplit(vault: string, id: string, file = false) {
    const left = currentNote.value
    // Below 768px the split is hidden, and it is a note-page feature (media-6 C1.1): in place then.
    if (splitOpens(!!globalThis.matchMedia?.(NARROW_QUERY).matches, !!left) === 'here')
      return file ? navigateTo(filePath(vault, id)) : go(vault, id)
    // Two editors on one file would overwrite each other.
    if (!file && left?.vault === vault && left.id === id) {
      toast.show(t('shell.alreadyOpen'))
      return
    }
    const kind = file ? 'file' : 'note'
    if (splitShows(vault, id, kind)) return
    // The note it replaces may hold edits not on disk (a refused save): its editor asks first.
    if (!await leaveRightPane()) return
    state.value.split = id
    state.value.splitVault = vault
    state.value.splitKind = kind
  }

  function dropSplit() {
    state.value.split = null
    state.value.splitVault = null
    state.value.splitKind = 'note'
  }

  /** The right pane's `kind` item moved to `to` or went away (`null`): it follows, or closes. */
  async function splitMoved(vault: string, from: string, to: string | null, folder: boolean, kind: 'note' | 'file') {
    const split = state.value.splitVault === vault && state.value.splitKind === kind ? state.value.split : null
    if (!split || !movesWith(split, from, folder)) return
    // Deleted: nothing left to save. Moved elsewhere with an unsaved edit: its editor asks
    // first; staying keeps the text, whose save then says the note moved (409 `gone`).
    if (to === null) dropSplit()
    else if (await leaveRightPane()) state.value.split = movedTo(split, from, to)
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
      || splitShows(vault, id, 'note')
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

  /**
   * After a create, opens `id`; when the server held the file (`existed`, a 409) but the index
   * does not list it (a frontmatter it cannot parse, PRD-049 D16), says so and opens nothing.
   */
  async function openCreated(vault: string, id: string, existed: boolean) {
    // A list that failed to load proves nothing: open as before (the page says why).
    const listed = await refreshVaultNotes(vault)
    if (existed && listed && !notesOf(vault).some(n => n.id === id)) {
      toast.show(t('sidebar.unreadableNote', { path: `${id}.md` }), 'error')
      return
    }
    await go(vault, id)
  }

  /** Creates `id` with a `# heading` (an existing note just opens), then shows it. */
  async function createNote(vault: string, id: string, content = `# ${id.split('/').pop()}\n\n`) {
    let existed = false
    try {
      await $fetch(vaultApi(vault, 'notes'), { method: 'POST', body: { id, content } })
    }
    catch (error) {
      if ((error as { statusCode?: number }).statusCode !== 409) {
        toast.show(refusedMessage(error, t) ?? t('sidebar.actionFailed'), 'error')
        return
      }
      existed = true
    }
    await openCreated(vault, id, existed)
  }

  /** "New note" (in `folder`: "New note here"): `untitled`, `untitled-2`, … */
  async function newNote(vault: string, dir = '', content?: string) {
    // No folder = the vault root: the first content root when the vault has some (PRD-047 Q4).
    const folder = dir || (vaultInfo(vault)?.roots?.[0] ?? '')
    const base = (folder ? `${folder}/` : '') + slugifyNoteId(t('note.untitled'))
    const ids = new Set(notesOf(vault).map(n => n.id))
    if (folder) setFolderExpanded(vault, folder, true)
    // The bound is on POSTs only: listed names are skipped freely.
    let posts = 0
    for (let i = 1; posts < 100; i++) {
      const id = i === 1 ? base : `${base}-${i}`
      if (ids.has(id)) continue
      posts++
      try {
        await $fetch(vaultApi(vault, 'notes'), { method: 'POST', body: { id, content: content ?? `# ${t('note.untitled')}\n\n` } })
      }
      catch (error) {
        // 409: a file the list lacks holds that name (a note the index cannot read): never open it.
        if ((error as { statusCode?: number }).statusCode === 409) continue
        toast.show(refusedMessage(error, t) ?? t('sidebar.actionFailed'), 'error')
        return
      }
      await refreshVaultNotes(vault)
      await go(vault, id)
      return
    }
    toast.show(t('sidebar.actionFailed'), 'error')
  }

  /**
   * "New note from template…" (PRD-049): the palette picks one, then `newNote` in `dir` with its
   * text, variables filled.
   */
  function newFromTemplate(vault: string, dir = '') {
    palette.open('template', { onPick: path => createFromTemplate(vault, dir, path) })
  }

  async function createFromTemplate(vault: string, dir: string, path: string) {
    let text: string
    try {
      text = (await $fetch<{ text: string }>(templatesApi(vault, path))).text
    }
    catch (error) {
      toast.show(refusedMessage(error, t) ?? t('sidebar.actionFailed'), 'error')
      return
    }
    const filled = expandTemplate(text, { title: t('note.untitled'), now: new Date(), locale: locale.value })
    await newNote(vault, dir, fromTemplate(filled).content)
  }

  /** "New folder" (in `dir`, else the vault root as `newNote`): opens the name dialog. */
  function newFolder(vault: string, dir = '') {
    state.value.creatingFolder = { vault, parent: dir || (vaultInfo(vault)?.roots?.[0] ?? '') }
  }

  /**
   * "Today's note" (PRD-044 decision 7): from the vault's Foam template when it has one, else
   * `journal/YYYY-MM-DD` with the journal tag; an existing one just opens.
   */
  async function todaysNote(vault: string) {
    try {
      const { id, created } = await openDailyNote({
        template: () => $fetch<{ template: string | null }>(vaultApi(vault, 'daily-template')).then(r => r.template),
        create: (id, content) => $fetch(vaultApi(vault, 'notes'), { method: 'POST', body: { id, content } }).then(() => true, (error) => {
          if ((error as { statusCode?: number }).statusCode === 409) return false
          throw error
        }),
      }, new Date())
      await openCreated(vault, id, !created)
    }
    catch (error) {
      toast.show(refusedMessage(error, t) ?? t('sidebar.actionFailed'), 'error')
    }
  }

  /**
   * A note or folder (`folder`) moved to `to` or went away (`null`), here or in another window
   * (the `moved` event, ADR-028 § 7): tabs, the split, the URL, recent and last notes and the
   * open folders follow. Running it twice (the answer, then the event) changes nothing more.
   */
  async function itemMoved(vault: string, from: string, to: string | null, folder: boolean) {
    const follow = (id: string) => movesWith(id, from, folder) ? to === null ? null : movedTo(id, from, to) : id
    setTabs(vault, moveTabs(tabsOf(vault), from, to, folder))
    const last = lastNote(vault)
    if (last && follow(last) !== last) write(lastNoteKey(vault), follow(last))
    const recent = recentNotes(vault)
    if (recent.some(id => follow(id) !== id))
      write(recentKey(vault), recent.map(follow).filter((id): id is string => id !== null))
    if (folder) moveExpanded(vault, from, to)
    void fileMoved(vault, from, to, folder)
    await splitMoved(vault, from, to, folder, 'note')
    await refreshVaultNotes(vault)
    const left = currentNote.value
    if (left?.vault !== vault || follow(left.id) === left.id) return
    const next = follow(left.id)
    if (next) return navigateTo(notePath(vault, next), { replace: true })
    const tabs = tabsOf(vault)
    const open = tabs.list[tabs.active]
    return navigateTo(open ? notePath(vault, open) : `/v/${encodeURIComponent(vault)}`, { replace: true })
  }

  /** "Move anyway?" (`NoteDialogs`): true to move past an unsaved edit in another note. */
  function askMove(): Promise<boolean> {
    moveAnswer?.(false)
    state.value.askingMove = true
    return new Promise((resolve) => {
      moveAnswer = resolve
    })
  }

  function answerMove(go: boolean) {
    moveAnswer?.(go)
    moveAnswer = null
    state.value.askingMove = false
  }

  /** A folder as the toasts say it: "Vault root" for the root or the first content root (Q4). */
  function folderLabel(vault: string, folder: string) {
    return folder === (vaultInfo(vault)?.roots?.[0] ?? '') ? t('tree.vaultRoot') : folder
  }

  /**
   * Moves or renames a note or folder to `to` (ADR-028): the editors in it save first (a failed
   * save stops it), then tabs, panes and the URL follow, and a toast (a live region) says where
   * it went and the links rewritten. Returns the refusal as a sentence, or null once moved (or
   * when the user chose not to move past an unsaved edit elsewhere). `file`: an attachment, moved
   * through its own route (MR2); the notes that link it are rewritten and fetched again.
   */
  async function relocate(vault: string, from: string, to: string, folder: boolean, file = false): Promise<string | null> {
    const name = to.slice(to.lastIndexOf('/') + 1)
    const where = folderLabel(vault, parentFolder(to))
    const unsaved = await flushVault(vault, from, folder)
    if (unsaved.item) return t('tree.unsaved')
    // An edit elsewhere the move may rewrite under it: the user chooses.
    if (unsaved.others && !await askMove()) return null
    let answer: { id?: string, path?: string, links?: LinksReport }
    try {
      answer = file
        ? await $fetch(attachmentApi(vault, from), { method: 'PATCH', body: { newPath: to } })
        : folder
          ? await $fetch(folderApi(vault, from), { method: 'PATCH', body: { newPath: to } })
          : await $fetch(noteApi(vault, from), { method: 'PATCH', body: { newId: to } })
    }
    catch (error) {
      const data = (error as { data?: { error?: string } }).data
      return refusal(error, t, { name, folder: where }) ?? refusedMessage(error, t) ?? data?.error ?? t('sidebar.actionFailed')
    }
    toast.show(moveSummary(where, answer.links, t))
    if (file) {
      // No tab or pin names a file: the tree's list, the notes whose links were rewritten, and
      // the media page's URL when it shows this file.
      await Promise.all([refreshAttachments(vault), refreshVaultNotes(vault)])
      await fileMoved(vault, from, answer.path ?? to, false)
      return null
    }
    await itemMoved(vault, from, (folder ? answer.path : answer.id) ?? to, folder)
    return null
  }

  /** Moves a note, folder or file into folder `target` ('' = the vault root): Move to… and a tree drop (M3). */
  async function moveInto(vault: string, from: string, target: string, folder: boolean, file = false) {
    const name = from.slice(from.lastIndexOf('/') + 1)
    const refused = await relocate(vault, from, target ? `${target}/${name}` : name, folder, file)
    if (refused) toast.show(refused, 'error')
  }

  /** "Move to…": the palette's folder mode, then the move; a refusal is an error toast. */
  function moveTo(vault: string, from: string, folder: boolean, file = false) {
    palette.open('folder', {
      moving: { path: from, folder },
      onPick: target => moveInto(vault, from, target, folder, file),
    })
  }

  /**
   * A vault event: a move made anywhere is followed; a note written or deleted elsewhere is
   * checked by its pane (`NotePane`), every pane on an `index` event (a folder deleted).
   */
  function vaultEvent(vault: string, event: VaultInvalidateClientEvent) {
    if (event.reason === 'moved' && event.path && event.to) void itemMoved(vault, event.path, event.to, !!event.folder)
    else if (event.reason === 'note-write' && event.noteId) noteChanged(vault, event.noteId)
    else if (event.reason === 'index') vaultChanged(vault)
  }

  return {
    state,
    currentNote,
    currentFile,
    fileMoved,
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
    newFromTemplate,
    newFolder,
    todaysNote,
    itemMoved,
    relocate,
    answerMove,
    moveInto,
    moveTo,
    vaultEvent,
    toggleSidebar: () => { state.value.sidebarHidden = !state.value.sidebarHidden },
    toggleRail: () => { state.value.railHidden = !state.value.railHidden },
  }
}
