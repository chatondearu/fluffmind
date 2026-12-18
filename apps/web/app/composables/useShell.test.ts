import { beforeEach, describe, expect, it, vi } from 'vitest'
import { computed, reactive, ref } from 'vue'

// Nuxt auto-imports and the app's i18n and toasts, stubbed before the module loads.
const fetch = vi.fn()
const navigateTo = vi.fn()
const toast = { show: vi.fn(), copy: vi.fn() }
const palette = { open: vi.fn(), close: vi.fn() }
const storage = new Map<string, string>()
const states = new Map<string, unknown>()
const route = reactive({ path: '/v/handbook/n/guides/a', params: { vault: 'handbook', slug: ['guides', 'a'] } as Record<string, unknown> })
vi.mock('@fluffmind/design-system/src/components', () => ({ useToast: () => toast }))
vi.mock('vue-i18n', async importOriginal => ({
  ...await importOriginal<object>(),
  useI18n: () => ({ t: (key: string, params?: object) => params ? `${key}${JSON.stringify(params)}` : key }),
}))
vi.stubGlobal('computed', computed)
vi.stubGlobal('$fetch', fetch)
vi.stubGlobal('navigateTo', navigateTo)
vi.stubGlobal('useRoute', () => route)
vi.stubGlobal('useState', (key: string, init: () => unknown) => {
  if (!states.has(key)) states.set(key, ref(init()))
  return states.get(key)
})
vi.stubGlobal('usePalette', () => palette)
vi.stubGlobal('vaultApi', (vault: string, path: string) => `/api/${path}?vault=${vault}`)
vi.stubGlobal('noteApi', (vault: string, id: string) => `/api/notes/${id}?vault=${vault}`)
vi.stubGlobal('folderApi', (vault: string, path: string) => `/api/folders/${path}?vault=${vault}`)
vi.stubGlobal('attachmentApi', (vault: string, path: string) => `/api/attachments/${path}?vault=${vault}`)
vi.stubGlobal('notePath',(vault: string, id: string) => `/v/${vault}/n/${id}`)
vi.stubGlobal('filePath', (vault: string, path: string) => `/v/${vault}/f/${path}`)
vi.stubGlobal('htmlPagePath', (vault: string, path: string) => `/v/${vault}/p/${path}`)
vi.stubGlobal('localStorage', {
  getItem: (k: string) => storage.get(k) ?? null,
  setItem: (k: string, v: string) => void storage.set(k, v),
})

const { useShell } = await import('./useShell')
const { changedNotes, noteKey, onNoteOpen } = await import('./useOpenNotes')
const { setFolderExpanded } = await import('./useVaultTree')

const tabs = () => JSON.parse(storage.get('fluffmind-tabs:handbook') ?? 'null')

beforeEach(() => {
  storage.clear()
  states.clear()
  fetch.mockReset()
  fetch.mockResolvedValue({ notes: [] })
  navigateTo.mockReset()
  toast.show.mockReset()
  storage.set('fluffmind-tabs:handbook', JSON.stringify({ list: ['guides/a', 'roadmap', 'guides/deep/c'], active: 0 }))
  storage.set('fluffmind-last-note:handbook', JSON.stringify('guides/a'))
  storage.set('fluffmind-recent:handbook', JSON.stringify(['guides/a', 'roadmap']))
})

describe('useShell new note at the root (issue 258)', () => {
  it('with no folder, creates in the first content root of the vault', async () => {
    const { vaultIds } = await import('./useVaults')
    fetch.mockImplementation(async (url: string) => url === '/api/vaults'
      ? [{ id: 'handbook', name: 'Handbook', role: 'owner', roots: ['content', 'extra'] }]
      : url === '/api/session' ? { mode: 'none' } : { notes: [] })
    await vaultIds()
    await useShell().newNote('handbook')
    const created = fetch.mock.calls.find(([, opts]) => opts?.method === 'POST')
    expect(created?.[1].body.id).toBe('content/note-untitled')
    // Open folders are module state: leave none behind for the move tests.
    setFolderExpanded('handbook', 'content', false)
  })

  it('takes the next name when the server holds the file (409), never opening a note it lacks', async () => {
    fetch.mockImplementation(async (url: string, opts?: { method?: string, body?: { id: string } }) => {
      if (opts?.method === 'POST' && opts.body?.id === 'ideas/note-untitled') throw { statusCode: 409 }
      return url === '/api/vaults' ? [{ id: 'handbook', name: 'Handbook', role: 'owner' }] : { notes: [] }
    })
    await useShell().newNote('handbook', 'ideas', '# From template\n')
    const posts = fetch.mock.calls.filter(([, opts]) => opts?.method === 'POST').map(([, opts]) => opts.body)
    expect(posts).toEqual([{ id: 'ideas/note-untitled', content: '# From template\n' }, { id: 'ideas/note-untitled-2', content: '# From template\n' }])
    expect(navigateTo.mock.calls.at(-1)?.[0]).toBe('/v/handbook/n/ideas/note-untitled-2')
    expect(toast.show).not.toHaveBeenCalled()
    setFolderExpanded('handbook', 'ideas', false)
  })

  it('100 listed untitled names do not count against the bound on creates', async () => {
    const notes = Array.from({ length: 100 }, (_, i) => ({ id: i ? `many/note-untitled-${i + 1}` : 'many/note-untitled' }))
    fetch.mockImplementation(async (url: string, opts?: { method?: string }) => opts?.method === 'POST'
      ? {}
      : url === '/api/vaults' ? [{ id: 'handbook', name: 'Handbook', role: 'owner' }] : { notes })
    const { refreshVaultNotes } = await import('./useVaultTree')
    await refreshVaultNotes('handbook')
    await useShell().newNote('handbook', 'many', '# From template\n')
    const posts = fetch.mock.calls.filter(([, opts]) => opts?.method === 'POST').map(([, opts]) => opts.body.id)
    expect(posts).toEqual(['many/note-untitled-101'])
    expect(toast.show).not.toHaveBeenCalled()
    setFolderExpanded('handbook', 'many', false)
  })

  it('a refused create says so and opens nothing', async () => {
    fetch.mockImplementation(async (_url: string, opts?: { method?: string }) => {
      if (opts?.method === 'POST') throw { statusCode: 400, data: { error: 'Path "x" is outside configured content roots' } }
      return { notes: [] }
    })
    await useShell().newNote('handbook', 'ideas', '# From template\n')
    expect(navigateTo).not.toHaveBeenCalled()
    expect(toast.show).toHaveBeenCalledOnce()
    expect(toast.show.mock.calls[0]![1]).toBe('error')
    setFolderExpanded('handbook', 'ideas', false)
  })

  // PRD-049 D16: a 409 on a named create opens the note only when the index lists it.
  function serverHolds(listed: string[]) {
    fetch.mockImplementation(async (url: string, opts?: { method?: string }) => {
      if (opts?.method === 'POST') throw { statusCode: 409 }
      if (url.startsWith('/api/daily-template')) return { template: null }
      return { notes: listed.map(id => ({ id })) }
    })
  }
  const postedId = () => fetch.mock.calls.find(([, opts]) => opts?.method === 'POST')?.[1].body.id as string

  it('a named create onto a file the index lacks says so and opens nothing', async () => {
    serverHolds([])
    await useShell().createNote('handbook', 'broken')
    expect(navigateTo).not.toHaveBeenCalled()
    expect(toast.show).toHaveBeenCalledWith('sidebar.unreadableNote{"path":"broken.md"}', 'error')
  })

  it('a named create onto a listed note opens it', async () => {
    serverHolds(['ideas'])
    await useShell().createNote('handbook', 'ideas')
    expect(navigateTo.mock.calls.at(-1)?.[0]).toBe('/v/handbook/n/ideas')
    expect(toast.show).not.toHaveBeenCalled()
  })

  it('a named create whose list refresh fails opens as before (no false toast)', async () => {
    fetch.mockImplementation(async (_url: string, opts?: { method?: string }) => {
      throw { statusCode: opts?.method === 'POST' ? 409 : 502 }
    })
    await useShell().createNote('handbook', 'offline')
    expect(navigateTo.mock.calls.at(-1)?.[0]).toBe('/v/handbook/n/offline')
    expect(toast.show).not.toHaveBeenCalled()
  })

  it('today\'s note onto a file the index lacks says so and opens nothing', async () => {
    serverHolds([])
    await useShell().todaysNote('handbook')
    expect(navigateTo).not.toHaveBeenCalled()
    expect(toast.show).toHaveBeenCalledWith(`sidebar.unreadableNote{"path":"${postedId()}.md"}`, 'error')
  })

  it('today\'s note already listed opens it', async () => {
    serverHolds([])
    const { todaysNote } = useShell()
    // List the id the first call posts, then ask again.
    await todaysNote('handbook')
    const id = postedId()
    serverHolds([id])
    navigateTo.mockReset()
    toast.show.mockReset()
    await todaysNote('handbook')
    expect(navigateTo.mock.calls.at(-1)?.[0]).toBe(`/v/handbook/n/${id}`)
    expect(toast.show).not.toHaveBeenCalled()
  })

  it('"New folder" with no folder asks for a name in the first content root', async () => {
    const { vaultIds } = await import('./useVaults')
    fetch.mockImplementation(async (url: string) => url === '/api/vaults'
      ? [{ id: 'handbook', name: 'Handbook', role: 'owner', roots: ['content', 'extra'] }]
      : url === '/api/session' ? { mode: 'none' } : { notes: [] })
    await vaultIds()
    const { state, newFolder } = useShell()
    newFolder('handbook')
    expect(state.value.creatingFolder).toEqual({ vault: 'handbook', parent: 'content' })
    newFolder('handbook', 'guides')
    expect(state.value.creatingFolder).toEqual({ vault: 'handbook', parent: 'guides' })
  })
})

describe('useShell moves (ADR-028 § 7)', () => {
  it('follows a folder moved in another window: tabs, split, URL, recent, last note, open folders', async () => {
    const shell = useShell()
    for (const folder of ['guides', 'guides/deep', 'other']) setFolderExpanded('handbook', folder, true)
    shell.state.value.split = 'guides/b'
    shell.state.value.splitVault = 'handbook'
    shell.vaultEvent('handbook', { type: 'vault-invalidate', workspaceId: 'handbook', reason: 'moved', path: 'guides', to: 'archive/guides', folder: true })
    await vi.waitFor(() => expect(navigateTo).toHaveBeenCalled())
    expect(tabs()).toEqual({ list: ['archive/guides/a', 'roadmap', 'archive/guides/deep/c'], active: 0 })
    expect(shell.state.value.split).toBe('archive/guides/b')
    expect(navigateTo).toHaveBeenCalledWith('/v/handbook/n/archive/guides/a', { replace: true })
    expect(JSON.parse(storage.get('fluffmind-last-note:handbook')!)).toBe('archive/guides/a')
    expect(JSON.parse(storage.get('fluffmind-recent:handbook')!)).toEqual(['archive/guides/a', 'roadmap'])
    expect(JSON.parse(storage.get('fluffmind-sidebar-expanded:handbook')!)).toEqual(['archive/guides', 'archive/guides/deep', 'other'])
  })

  it('follows a note moved, and a second time (the answer, then the event) changes nothing more', async () => {
    const shell = useShell()
    await shell.itemMoved('handbook', 'roadmap', 'plans/roadmap', false)
    await shell.itemMoved('handbook', 'roadmap', 'plans/roadmap', false)
    expect(tabs().list).toEqual(['guides/a', 'plans/roadmap', 'guides/deep/c'])
    // The left pane shows another note: it stays.
    expect(navigateTo).not.toHaveBeenCalled()
  })

  it('closes the tabs of a deleted folder and shows the next one', async () => {
    const shell = useShell()
    await shell.itemMoved('handbook', 'guides', null, true)
    expect(tabs()).toEqual({ list: ['roadmap'], active: 0 })
    expect(navigateTo).toHaveBeenCalledWith('/v/handbook/n/roadmap', { replace: true })
  })

  it('tells an open pane its note was written elsewhere', () => {
    const shell = useShell()
    shell.vaultEvent('handbook', { type: 'vault-invalidate', workspaceId: 'handbook', reason: 'note-write', noteId: 'roadmap' })
    expect(changedNotes[noteKey('handbook', 'roadmap')]).toBe(1)
  })

  it('moves after the editors in it saved, and says where with the links rewritten', async () => {
    const shell = useShell()
    const flush = vi.fn(async () => {})
    onNoteOpen({ vault: 'handbook', id: () => 'guides/a', flush, unsaved: () => false, hash: () => null })
    fetch.mockImplementation(async (_url: string, opts?: { method?: string }) => opts?.method === 'PATCH'
      ? { path: 'archive/guides', links: { notes: 2, links: 3, skipped: [] } }
      : { notes: [] })
    expect(await shell.relocate('handbook', 'guides', 'archive/guides', true)).toBeNull()
    expect(flush).toHaveBeenCalledOnce()
    expect(fetch).toHaveBeenCalledWith('/api/folders/guides?vault=handbook', { method: 'PATCH', body: { newPath: 'archive/guides' } })
    expect(toast.show.mock.calls[0]![0]).toContain('tree.moved{"folder":"archive"}')
    expect(toast.show.mock.calls[0]![0]).toContain('tree.linksUpdated')
    expect(tabs().list[0]).toBe('archive/guides/a')
  })

  it('moves an attachment file through its own route, leaving tabs alone', async () => {
    const shell = useShell()
    fetch.mockImplementation(async (_url: string, opts?: { method?: string }) => opts?.method === 'PATCH'
      ? { path: 'archive/attachments/a.png', links: { notes: 1, links: 2, skipped: [] } }
      : { notes: [] })
    expect(await shell.relocate('handbook', 'guides/attachments/a.png', 'archive/attachments/a.png', false, true)).toBeNull()
    expect(fetch).toHaveBeenCalledWith('/api/attachments/guides/attachments/a.png?vault=handbook', { method: 'PATCH', body: { newPath: 'archive/attachments/a.png' } })
    expect(toast.show.mock.calls[0]![0]).toContain('tree.moved{"folder":"archive/attachments"}')
    expect(toast.show.mock.calls[0]![0]).toContain('tree.linksUpdated')
    expect(tabs().list).toEqual(['guides/a', 'roadmap', 'guides/deep/c'])

    fetch.mockRejectedValueOnce({ statusCode: 400, data: { error: 'type', reason: 'extension' } })
    expect(await shell.relocate('handbook', 'a.png', 'c.jpg', false, true))
      .toContain('tree.refused.extension{"name":"c.jpg"')
  })

  it('the media page follows its file: renamed, its folder moved, deleted (media-5)', async () => {
    const shell = useShell()
    Object.assign(route, { path: '/v/handbook/f/guides/attachments/a.png', params: { vault: 'handbook', path: ['guides', 'attachments', 'a.png'] } })
    try {
      expect(shell.currentNote.value).toBeNull()
      fetch.mockImplementation(async (_url: string, opts?: { method?: string }) => opts?.method === 'PATCH'
        ? { path: 'guides/attachments/b.png', links: { notes: 0, links: 0, skipped: [] } }
        : { notes: [] })
      await shell.relocate('handbook', 'guides/attachments/a.png', 'guides/attachments/b.png', false, true)
      expect(navigateTo).toHaveBeenLastCalledWith('/v/handbook/f/guides/attachments/b.png', { replace: true })

      await shell.itemMoved('handbook', 'guides', 'archive/guides', true)
      expect(navigateTo).toHaveBeenLastCalledWith('/v/handbook/f/archive/guides/attachments/a.png', { replace: true })

      // Another file, or a note of the same path, leaves the page alone.
      navigateTo.mockReset()
      await shell.fileMoved('handbook', 'guides/attachments/other.png', null, false)
      await shell.fileMoved('elsewhere', 'guides/attachments/a.png', null, false)
      expect(navigateTo).not.toHaveBeenCalled()

      await shell.fileMoved('handbook', 'guides/attachments/a.png', null, false)
      expect(navigateTo).toHaveBeenCalledWith('/v/handbook', { replace: true })
      expect(JSON.parse(storage.get('fluffmind-sidebar-expanded:handbook')!)).toContain('guides/attachments')
    }
    finally {
      setFolderExpanded('handbook', 'guides/attachments', false)
      Object.assign(route, { path: '/v/handbook/n/guides/a', params: { vault: 'handbook', slug: ['guides', 'a'] } })
    }
  })

  it('the HTML page follows its folder: moved (list fetched first), deleted', async () => {
    const shell = useShell()
    const { usePages } = await import('./usePages')
    fetch.mockResolvedValue({ pages: [{ path: 'guides/site/demo.html', size: 1 }] })
    const { pages } = usePages('handbook')
    await vi.waitFor(() => expect(pages.value).toHaveLength(1))
    Object.assign(route, { path: '/v/handbook/p/guides/site/demo.html', params: { vault: 'handbook', page: ['guides', 'site', 'demo.html'] } })
    try {
      fetch.mockResolvedValue({ notes: [], pages: [{ path: 'archive/guides/site/demo.html', size: 1 }] })
      navigateTo.mockImplementation(() => expect(pages.value?.[0]?.path).toBe('archive/guides/site/demo.html'))
      shell.vaultEvent('handbook', { type: 'vault-invalidate', workspaceId: 'handbook', reason: 'moved', path: 'guides', to: 'archive/guides', folder: true })
      await vi.waitFor(() => expect(navigateTo).toHaveBeenCalledWith('/v/handbook/p/archive/guides/site/demo.html', { replace: true }))

      navigateTo.mockReset()
      await shell.itemMoved('handbook', 'guides', null, true)
      expect(navigateTo).toHaveBeenCalledWith('/v/handbook', { replace: true })
    }
    finally {
      setFolderExpanded('handbook', 'guides/site', false)
      Object.assign(route, { path: '/v/handbook/n/guides/a', params: { vault: 'handbook', slug: ['guides', 'a'] } })
    }
  })

  it('opens a file in the right pane next to a note, and follows it: renamed, its folder moved, deleted (media-6)', async () => {
    const shell = useShell()
    await shell.openSplit('handbook', 'guides/attachments/a.png', true)
    expect(shell.state.value).toMatchObject({ split: 'guides/attachments/a.png', splitVault: 'handbook', splitKind: 'file' })
    // The left pane is left alone.
    expect(navigateTo).not.toHaveBeenCalled()

    fetch.mockImplementation(async (_url: string, opts?: { method?: string }) => opts?.method === 'PATCH'
      ? { path: 'guides/attachments/b.png', links: { notes: 0, links: 0, skipped: [] } }
      : { notes: [] })
    await shell.relocate('handbook', 'guides/attachments/a.png', 'guides/attachments/b.png', false, true)
    await vi.waitFor(() => expect(shell.state.value.split).toBe('guides/attachments/b.png'))

    await shell.itemMoved('handbook', 'guides', 'archive/guides', true)
    await vi.waitFor(() => expect(shell.state.value.split).toBe('archive/guides/attachments/b.png'))

    // Moved in another window: the `moved` event.
    shell.vaultEvent('handbook', { type: 'vault-invalidate', workspaceId: 'handbook', reason: 'moved', path: 'archive/guides/attachments/b.png', to: 'c.png', folder: false })
    await vi.waitFor(() => expect(shell.state.value.split).toBe('c.png'))

    await shell.fileMoved('handbook', 'c.png', null, false)
    await vi.waitFor(() => expect(shell.state.value.split).toBeNull())
    expect(shell.state.value.splitKind).toBe('note')
  })

  it('a note split ignores a file of the same path; with no note on the left a file opens in place', async () => {
    const shell = useShell()
    await shell.openSplit('handbook', 'roadmap')
    await shell.fileMoved('handbook', 'roadmap', null, false)
    expect(shell.state.value).toMatchObject({ split: 'roadmap', splitKind: 'note' })
    // A file split is never "already open" against the left note.
    await shell.openSplit('handbook', 'guides/a', true)
    expect(toast.show).not.toHaveBeenCalled()
    expect(shell.state.value).toMatchObject({ split: 'guides/a', splitKind: 'file' })

    Object.assign(route, { path: '/v/handbook/f/x.png', params: { vault: 'handbook', path: ['x.png'] } })
    try {
      await shell.openSplit('handbook', 'y.png', true)
      expect(navigateTo).toHaveBeenCalledWith('/v/handbook/f/y.png')
    }
    finally {
      Object.assign(route, { path: '/v/handbook/n/guides/a', params: { vault: 'handbook', slug: ['guides', 'a'] } })
    }
  })

  it('saves every editor of the vault first, and asks when one elsewhere still holds edits', async () => {
    const shell = useShell()
    let dirty = true
    const flush = vi.fn(async () => {})
    // `links` links to the moved note: the move may rewrite it under its unsaved edit.
    onNoteOpen({ vault: 'handbook', id: () => 'links', flush, unsaved: () => dirty, hash: () => null })
    fetch.mockImplementation(async (_url: string, opts?: { method?: string }) => opts?.method === 'PATCH'
      ? { id: 'plans/roadmap', links: { notes: 1, links: 1, skipped: [] } }
      : { notes: [] })

    const declined = shell.relocate('handbook', 'roadmap', 'plans/roadmap', false)
    await vi.waitFor(() => expect(shell.state.value.askingMove).toBe(true))
    expect(flush).toHaveBeenCalledOnce()
    shell.answerMove(false)
    expect(await declined).toBeNull()
    expect(fetch).not.toHaveBeenCalledWith(expect.anything(), expect.objectContaining({ method: 'PATCH' }))

    const accepted = shell.relocate('handbook', 'roadmap', 'plans/roadmap', false)
    await vi.waitFor(() => expect(shell.state.value.askingMove).toBe(true))
    shell.answerMove(true)
    expect(await accepted).toBeNull()
    expect(fetch).toHaveBeenCalledWith('/api/notes/roadmap?vault=handbook', { method: 'PATCH', body: { newId: 'plans/roadmap' } })
    expect(shell.state.value.askingMove).toBe(false)
    dirty = false
  })

  it('stops before the move when an editor in it cannot save, and names a refusal', async () => {
    const shell = useShell()
    let stuck = true
    onNoteOpen({ vault: 'handbook', id: () => 'guides/deep/c', flush: async () => {}, unsaved: () => stuck, hash: () => null })
    expect(await shell.relocate('handbook', 'guides', 'archive/guides', true)).toBe('tree.unsaved')
    expect(fetch).not.toHaveBeenCalled()
    stuck = false

    fetch.mockRejectedValueOnce({ statusCode: 409, data: { error: 'taken', reason: 'exists' } })
    expect(await shell.relocate('handbook', 'roadmap', 'plans/roadmap', false))
      .toBe('tree.refused.exists{"name":"roadmap","folder":"plans"}')
    expect(tabs().list).toContain('roadmap')
  })
})
