import { afterEach, describe, expect, it, vi } from 'vitest'
import { computed, ref } from 'vue'

import { writtenAfterSave, type WrittenFrontmatter } from '../utils/note-source'
import type { BoardFile } from './useBoardAutosave'

// Nuxt auto-imports, stubbed before the module loads.
const fetch = vi.fn()
vi.stubGlobal('$fetch', fetch)
vi.stubGlobal('vaultApi', (vault: string, path: string) => `/api/${path}?vault=${vault}`)

const { useBoardAutosave } = await import('./useBoardAutosave')
const { closeHook } = await import('../utils/window-close')
const { useLeaveGuard } = await import('./useLeaveGuard')

const HASH_1 = 'a'.repeat(64)
const HASH_2 = 'b'.repeat(64)
const puts = () => fetch.mock.calls.filter(([, init]) => init?.method === 'PUT')

afterEach(() => fetch.mockReset())

function board(content = '## Todo\n- [ ] one\n') {
  const file = ref<{ content: string, frontmatter: Record<string, unknown> } | null>({ content, frontmatter: { 'kanban-plugin': 'basic' } })
  return { file, saver: useBoardAutosave({ vault: 'hand book', id: 'boards/sprint', file }) }
}

describe('useBoardAutosave', () => {
  it('writes the file through the vault API, each write after the first naming the last hash', async () => {
    fetch.mockImplementation(async (_url, init) => init?.method === 'PUT' ? { contentHash: puts().length === 1 ? HASH_1 : HASH_2 } : { notes: [] })
    const { file, saver } = board()
    await saver.saveNow()
    expect(puts()).toHaveLength(0)

    file.value = { ...file.value!, content: '## Todo\n- [ ] two\n' }
    expect(saver.dirty.value).toBe(true)
    await saver.saveNow()
    const [url, first] = puts()[0]!
    expect(url).toBe('/api/notes/boards/sprint?vault=hand%20book')
    expect(first.body).toEqual({ content: '## Todo\n- [ ] two\n', frontmatter: { 'kanban-plugin': 'basic' } })
    expect(saver.dirty.value).toBe(false)

    file.value = { ...file.value!, content: '## Todo\n- [x] two\n' }
    await saver.saveNow()
    expect(puts()[1]![1].body.expectedContentHash).toBe(HASH_1)
    expect(saver.status.value).toBe('saved')
  })

  it('names the hash of the file as read on the first save: a card added elsewhere is never lost', async () => {
    fetch.mockImplementation(async (_url, init) => {
      if (init?.method === 'PUT') throw Object.assign(new Error('conflict'), { statusCode: 409 })
      return { notes: [] }
    })
    const file = ref<{ content: string, frontmatter: Record<string, unknown> } | null>({ content: '## Todo\n', frontmatter: {} })
    const saver = useBoardAutosave({ vault: 'v', id: 'b', file, contentHash: HASH_1 })
    file.value = { ...file.value!, content: '## Doing\n' }
    await saver.saveNow()
    expect(puts()[0]![1].body.expectedContentHash).toBe(HASH_1)
    expect(saver.status.value).toBe('error')
    expect(saver.dirty.value).toBe(true)
  })

  it('a board refused with a 409 asks before it is left (NoteBoard\'s guard)', async () => {
    fetch.mockImplementation(async (_url, init) => {
      if (init?.method === 'PUT') throw Object.assign(new Error('conflict'), { statusCode: 409 })
      return { notes: [] }
    })
    const { file, saver } = board()
    file.value = { ...file.value!, content: '## Todo\n- [ ] dragged\n' }
    const guard = useLeaveGuard({
      unsaved: () => saver.status.value === 'error' || saver.dirty.value,
      flush: saver.flush,
      routes: false,
    })
    const answer = guard.confirmLeave()
    await vi.waitFor(() => expect(guard.leaving.value).toBe(true))
    expect(puts()).toHaveLength(1)
    guard.settle(false)
    expect(await answer).toBe(false)
  })

  it('never overwrites a change made elsewhere: a 409 is an error, the next write names the same hash', async () => {
    let n = 0
    fetch.mockImplementation(async (_url, init) => {
      if (init?.method !== 'PUT') return { notes: [] }
      n += 1
      if (n === 1) return { contentHash: HASH_1 }
      throw Object.assign(new Error('conflict'), { statusCode: 409 })
    })
    const { file, saver } = board()
    file.value = { ...file.value!, content: 'a' }
    await saver.saveNow()
    file.value = { ...file.value!, content: 'b' }
    await saver.saveNow()
    expect(saver.status.value).toBe('error')
    expect(saver.errorMessage.value).toMatch(/changed/i)
    expect(saver.dirty.value).toBe(true)

    file.value = { ...file.value!, content: 'c' }
    await saver.saveNow()
    expect(puts().slice(1).map(([, init]) => init.body.expectedContentHash)).toEqual([HASH_1, HASH_1])

    // The desktop window's close tries once more (409 again): the failed write keeps the window
    // open unless the user says "Close anyway".
    const ask = vi.fn(async () => false)
    const close = closeHook(undefined, ask)
    close.start()
    await vi.waitFor(() => expect(close.state()).toBe('stay'))
    expect(ask).toHaveBeenCalledOnce()
  })

  it('a remote server offline keeps the board and writes it with the same hash once back (RS6)', async () => {
    vi.useFakeTimers()
    let online = false
    fetch.mockImplementation(async (url, init) => {
      if (url === '/api/remotes') return [{ id: 'dedibox', status: online ? 'online' : 'offline' }]
      if (init?.method !== 'PUT') return { notes: [] }
      if (!online) throw Object.assign(new Error('bad gateway'), { statusCode: 502, data: { reason: 'offline', server: { id: 'dedibox', name: 'Dedibox' } } })
      return { contentHash: HASH_2 }
    })
    const file = ref<{ content: string, frontmatter: Record<string, unknown> } | null>({ content: '## Todo\n', frontmatter: {} })
    const saver = useBoardAutosave({ vault: 'dedibox~notes', id: 'b', file, contentHash: HASH_1 })
    file.value = { ...file.value!, content: '## Doing\n' }
    await saver.saveNow()
    expect(saver.remote.value?.reason).toBe('offline')
    expect(saver.dirty.value).toBe(true)
    online = true
    await vi.advanceTimersByTimeAsync(30_000)
    await vi.waitFor(() => expect(saver.status.value).toBe('saved'))
    expect(puts().map(([, init]) => init.body.expectedContentHash)).toEqual([HASH_1, HASH_1])
    expect(saver.dirty.value).toBe(false)
    vi.useRealTimers()
  })

  it('an undo back to the written board after a refused write clears the error', async () => {
    fetch.mockImplementation(async (_url, init) => {
      if (init?.method === 'PUT') throw Object.assign(new Error('bad gateway'), { statusCode: 502, data: { reason: 'offline', server: { id: 'dedibox', name: 'Dedibox' } } })
      return { notes: [] }
    })
    const { file, saver } = board()
    const before = file.value
    file.value = { ...file.value!, content: '## Doing\n' }
    await saver.saveNow()
    expect(saver.status.value).toBe('error')
    file.value = before
    await vi.waitFor(() => expect(saver.status.value).toBe('saved'))
    expect(saver.remote.value).toBeNull()
    expect(saver.errorMessage.value).toBeNull()
  })

  it('saves nothing while the file cannot be saved (a YAML error), then the fixed file', async () => {
    fetch.mockResolvedValue({ contentHash: HASH_1, notes: [] })
    const { file, saver } = board()
    file.value = null
    expect(saver.dirty.value).toBe(false)
    await saver.saveNow()
    expect(puts()).toHaveLength(0)
    file.value = { content: 'x', frontmatter: {} }
    await saver.saveNow()
    expect(puts()).toHaveLength(1)
  })

  it('flush (the desktop window closing) waits for the write in flight and the one queued behind it', async () => {
    let release = () => {}
    fetch.mockImplementation(async (_url, init) => {
      if (init?.method !== 'PUT') return { notes: [] }
      if (puts().length === 1) await new Promise<void>((resolve) => { release = resolve })
      return { contentHash: HASH_1 }
    })
    const { file, saver } = board()
    file.value = { ...file.value!, content: 'a' }
    const first = saver.saveNow()
    file.value = { ...file.value!, content: 'b' }
    let flushed = false
    const flush = saver.flush().then(() => { flushed = true })
    await Promise.resolve()
    expect(flushed).toBe(false)
    release()
    await Promise.all([first, flush])
    expect(puts().map(([, init]) => init.body.content)).toEqual(['a', 'b'])
    expect(saver.dirty.value).toBe(false)
  })

  it('sends Markdown mode\'s frontmatter as typed, never with the properties; a refusal keeps it (PRD-049 D17)', async () => {
    const typed = '---\nkanban-plugin: basic # c\ntags: [a]\n---\n'
    let refuse = true
    fetch.mockImplementation(async (_url, init) => {
      if (init?.method !== 'PUT') return { notes: [] }
      if (refuse) throw Object.assign(new Error('bad'), { statusCode: 400, data: { reason: 'bad-frontmatter', error: 'The frontmatter does not parse: x' } })
      return { contentHash: HASH_1, frontmatterText: init.body.frontmatterText }
    })
    const onSaved = vi.fn()
    const file = ref<BoardFile | null>({ content: '## Todo\n', frontmatter: { 'kanban-plugin': 'basic' } })
    const saver = useBoardAutosave({ vault: 'v', id: 'b', file, onSaved })
    file.value = { content: '## Todo\n', frontmatter: { 'kanban-plugin': 'basic', 'tags': ['a'] }, frontmatterText: typed }
    await saver.saveNow()
    expect(puts()[0]![1].body).toEqual({ content: '## Todo\n', frontmatterText: typed })
    expect(saver.errorMessage.value).toMatch(/does not read as properties.*does not parse: x/)
    expect(saver.dirty.value).toBe(true)
    expect(onSaved).not.toHaveBeenCalled()

    refuse = false
    await saver.saveNow()
    expect(saver.status.value).toBe('saved')
    expect(onSaved).toHaveBeenCalledWith(file.value, typed)
    // A comment typed there is an edit to save.
    file.value = { ...file.value!, frontmatterText: typed.replace('tags', '# new\ntags') }
    expect(saver.dirty.value).toBe(true)
  })

  it('a slow write\'s answer never replaces a newer frontmatter typed meanwhile (NoteBoard\'s onSaved)', async () => {
    const T1 = '---\nkanban-plugin: basic # one\n---\n'
    const T2 = '---\nkanban-plugin: basic # two\n---\n'
    const data = { 'kanban-plugin': 'basic' }
    let release = () => {}
    fetch.mockImplementation(async (_url, init) => {
      if (init?.method !== 'PUT') return { notes: [] }
      if (puts().length === 1) await new Promise<void>((resolve) => { release = resolve })
      return { contentHash: HASH_1, frontmatterText: init.body.frontmatterText }
    })
    // NoteBoard's board-mode file: the written text goes back while the properties match it.
    const markdown = ref(true)
    const written = ref<WrittenFrontmatter | null>({ text: T1, data })
    const content = ref('## Todo\n')
    const file = computed<BoardFile | null>(() => ({ content: content.value, frontmatter: data, frontmatterText: written.value?.text }))
    const saver = useBoardAutosave({
      vault: 'v',
      id: 'b',
      file,
      contentHash: HASH_1,
      onSaved: (saved, text) => { written.value = writtenAfterSave(written.value, saved, text, markdown.value) },
    })
    content.value = '## Doing\n'
    const first = saver.saveNow()
    // T2 typed, then back to the board (showBoard) while T1's write is in flight.
    written.value = { text: T2, data }
    markdown.value = false
    release()
    await first
    expect(written.value).toEqual({ text: T2, data })
    expect(saver.dirty.value).toBe(true)
    await saver.flush()
    expect(puts().map(([, init]) => init.body.frontmatterText)).toEqual([T1, T2])
    expect(saver.dirty.value).toBe(false)
  })

  it('a lossless mode switch marks the new form clean', async () => {
    const { file, saver } = board()
    file.value = { ...file.value!, content: `\n${file.value!.content}` }
    saver.markClean()
    expect(saver.dirty.value).toBe(false)
    await saver.saveNow()
    expect(puts()).toHaveLength(0)
  })
})
