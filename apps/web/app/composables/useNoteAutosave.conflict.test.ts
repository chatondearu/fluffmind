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

const READ_HASH = 'a'.repeat(64)
const puts = () => fetch.mock.calls.filter(([, init]) => init?.method === 'PUT')

afterEach(() => fetch.mockReset())

function editor(contentHash?: string) {
  const blocks = ref(parseMarkdownToDocument('Read\n').blocks)
  const saver = useNoteAutosave({
    vault: 'v',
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
})
