import { createEmptyBlock, setBlockPlainText } from '@fluffmind/editor-blocks/src/block-text'
import { parseMarkdownToDocument } from '@fluffmind/editor-blocks/src/document'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { ref } from 'vue'

// The note's writes go through `ofetch`; the vault list refresh through Nuxt's `$fetch`.
const fetch = vi.fn()
vi.mock('ofetch', () => ({ $fetch: fetch }))
vi.stubGlobal('$fetch', fetch)
vi.stubGlobal('vaultApi', (vault: string, path: string) => `/api/${path}?vault=${vault}`)

const { useNoteAutosave } = await import('./useNoteAutosave')
const { reopened } = await import('./useVaultInvalidate')

const READ_HASH = 'a'.repeat(64)
const puts = () => fetch.mock.calls.filter(([, init]) => init?.method === 'PUT')
const probes = () => fetch.mock.calls.filter(([url]) => url === '/api/remotes')

afterEach(() => {
  fetch.mockReset()
  vi.useRealTimers()
})

/** The binary's answer when it could not relay a call to the remote server (RS3). */
const unreachable = (reason: string) => Object.assign(new Error('bad gateway'), {
  statusCode: 502,
  data: { reason, server: { id: 'dedibox', name: 'Dedibox' } },
})

function editor(contentHash?: string, vault = 'v') {
  const blocks = ref(parseMarkdownToDocument('Read\n').blocks)
  const saver = useNoteAutosave({
    vault,
    noteId: ref('n'),
    title: ref(''),
    blocks,
    isNew: ref(false),
    frontmatter: ref({}),
    contentHash,
    onCreated: () => {},
  })
  saver.markClean()
  blocks.value = [setBlockPlainText(createEmptyBlock('paragraph'), 'Mine')]
  return { blocks, saver }
}

describe('useNoteAutosave', () => {
  it('names the hash of the file as read on the first save', async () => {
    fetch.mockImplementation(async (_url, init) => init?.method === 'PUT' ? { contentHash: 'b'.repeat(64) } : { notes: [] })
    const { saver } = editor(READ_HASH)
    await saver.saveNow()
    expect(puts()[0]![1].body.expectedContentHash).toBe(READ_HASH)
    expect(saver.status.value).toBe('saved')
  })

  it('a change made on disk before the first save is a conflict: the edit stays, unsaved', async () => {
    fetch.mockImplementation(async (_url, init) => {
      if (init?.method === 'PUT') throw Object.assign(new Error('conflict'), { statusCode: 409 })
      return { notes: [] }
    })
    const { blocks, saver } = editor(READ_HASH)
    await saver.saveNow()
    expect(saver.status.value).toBe('error')
    expect(saver.errorMessage.value).toMatch(/changed on disk/)
    expect(saver.isClean()).toBe(false)
    expect(blocks.value[0]!.inlines![0]!.value).toBe('Mine')
    // The next try names the same hash: still never overwritten.
    await saver.saveNow()
    expect(puts().map(([, init]) => init.body.expectedContentHash)).toEqual([READ_HASH, READ_HASH])
  })

  it('a remote server offline keeps the edit, then saves it with the old hash once the server is back (RS6)', async () => {
    vi.useFakeTimers()
    let online = false
    fetch.mockImplementation(async (url, init) => {
      if (url === '/api/remotes') return [{ id: 'dedibox', status: online ? 'online' : 'offline' }]
      if (init?.method !== 'PUT') return { notes: [] }
      if (!online) throw unreachable('offline')
      return { contentHash: 'b'.repeat(64) }
    })
    const { blocks, saver } = editor(READ_HASH, 'dedibox~notes')
    // The autosave's debounce ends: the save is refused.
    await vi.advanceTimersByTimeAsync(2_000)
    expect(puts()).toHaveLength(1)
    expect(saver.status.value).toBe('error')
    expect(saver.remote.value).toEqual({ reason: 'offline', server: { id: 'dedibox', name: 'Dedibox' } })
    expect(saver.isClean()).toBe(false)
    expect(blocks.value[0]!.inlines![0]!.value).toBe('Mine')

    // Every 30 s the server's status is asked for; no save while it is offline.
    await vi.advanceTimersByTimeAsync(30_000)
    expect(probes()).toHaveLength(1)
    expect(puts()).toHaveLength(1)

    online = true
    await vi.advanceTimersByTimeAsync(30_000)
    await vi.waitFor(() => expect(saver.status.value).toBe('saved'))
    expect(puts().map(([, init]) => init.body.expectedContentHash)).toEqual([READ_HASH, READ_HASH])
    expect(saver.remote.value).toBeNull()
    expect(saver.isClean()).toBe(true)
    // Saved: no more polling.
    await vi.advanceTimersByTimeAsync(60_000)
    expect(probes()).toHaveLength(2)
  })

  it('a note changed on the server meanwhile: the retry is the usual conflict, never an overwrite', async () => {
    let back = false
    fetch.mockImplementation(async (url, init) => {
      if (url === '/api/remotes') return [{ id: 'dedibox', status: 'online' }]
      if (init?.method !== 'PUT') return { notes: [] }
      if (!back) throw unreachable('offline')
      throw Object.assign(new Error('conflict'), { statusCode: 409 })
    })
    const { saver } = editor(READ_HASH, 'dedibox~conflict')
    await saver.saveNow()
    expect(saver.remote.value?.reason).toBe('offline')
    back = true
    // The vault's event stream opened again: the server answers.
    reopened['dedibox~conflict'] = 1
    await vi.waitFor(() => expect(puts()).toHaveLength(2))
    await vi.waitFor(() => expect(saver.errorMessage.value).toMatch(/changed on disk/))
    expect(saver.remote.value).toBeNull()
    expect(saver.status.value).toBe('error')
    expect(puts().map(([, init]) => init.body.expectedContentHash)).toEqual([READ_HASH, READ_HASH])
  })

  it('an undo back to the saved text while offline clears the refusal: no retry, nothing to ask', async () => {
    vi.useFakeTimers()
    fetch.mockImplementation(async (url, init) => {
      if (url === '/api/remotes') return [{ id: 'dedibox', status: 'offline' }]
      if (init?.method === 'PUT') throw unreachable('offline')
      return { notes: [] }
    })
    const { blocks, saver } = editor(READ_HASH, 'dedibox~undo')
    await vi.advanceTimersByTimeAsync(2_000)
    expect(saver.remote.value?.reason).toBe('offline')

    blocks.value = parseMarkdownToDocument('Read\n').blocks
    await vi.advanceTimersByTimeAsync(0)
    expect(saver.status.value).toBe('saved')
    expect(saver.remote.value).toBeNull()
    expect(saver.errorMessage.value).toBeNull()
    expect(saver.isClean()).toBe(true)
    await vi.advanceTimersByTimeAsync(60_000)
    expect(probes()).toHaveLength(0)
    expect(puts()).toHaveLength(1)
  })

  it('signed out of the server: the edit stays and nothing retries by itself', async () => {
    vi.useFakeTimers()
    fetch.mockImplementation(async (url, init) => {
      if (url === '/api/remotes') return [{ id: 'dedibox', status: 'signed-out' }]
      if (init?.method === 'PUT') throw unreachable('signed-out')
      return { notes: [] }
    })
    const { saver } = editor(READ_HASH, 'dedibox~signed')
    await vi.advanceTimersByTimeAsync(2_000)
    expect(saver.remote.value?.reason).toBe('signed-out')
    await vi.advanceTimersByTimeAsync(120_000)
    expect(probes()).toHaveLength(0)
    expect(puts()).toHaveLength(1)
    // A stream opening again only asks; the server is still signed out: no save.
    reopened['dedibox~signed'] = 1
    await vi.waitFor(() => expect(probes()).toHaveLength(1))
    await vi.advanceTimersByTimeAsync(2_000)
    expect(puts()).toHaveLength(1)
    expect(saver.isClean()).toBe(false)
  })
})
