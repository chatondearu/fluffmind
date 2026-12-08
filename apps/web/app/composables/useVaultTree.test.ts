import { afterEach, describe, expect, it, vi } from 'vitest'
import { nextTick, ref } from 'vue'

// Nuxt auto-imports, stubbed before the module loads.
const fetch = vi.fn()
vi.stubGlobal('$fetch', fetch)
vi.stubGlobal('vaultApi', (vault: string, path: string) => `/api/${path}?vault=${vault}`)

const { useVaultNotes } = await import('./useVaultTree')

afterEach(() => fetch.mockReset())

describe('useVaultNotes', () => {
  it('tells a failed first load from an empty vault', async () => {
    fetch.mockRejectedValueOnce(new Error('offline'))
    const down = useVaultNotes('down')
    await down.ready
    expect(down.error.value).toBe(true)
    expect(down.data.value).toBeUndefined()

    fetch.mockResolvedValueOnce({ notes: [] })
    const empty = useVaultNotes('empty')
    await empty.ready
    expect(empty.error.value).toBe(false)
    expect(empty.data.value?.notes).toEqual([])

    // Back online: the retry clears the error.
    fetch.mockResolvedValueOnce({ notes: [] })
    await down.refresh()
    expect(down.error.value).toBe(false)
  })

  it('fetches the new vault when its getter changes without a remount', async () => {
    fetch.mockResolvedValue({ notes: [] })
    const vault = ref('a')
    const { ready } = useVaultNotes(() => vault.value)
    await ready
    vault.value = 'b'
    await nextTick()
    expect(fetch.mock.calls.map(c => c[0])).toEqual(['/api/notes?vault=a', '/api/notes?vault=b'])
  })
})
