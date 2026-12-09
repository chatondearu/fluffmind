import { afterEach, describe, expect, it, vi } from 'vitest'

// Nuxt auto-imports, stubbed before the module loads.
const fetch = vi.fn()
vi.stubGlobal('$fetch', fetch)
const reload = vi.fn()
vi.stubGlobal('window', { location: { reload } })

const { firstVaultId, vaultIds } = await import('./useVaults')

afterEach(() => {
  fetch.mockReset()
  reload.mockReset()
})

describe('loadVaults', () => {
  it('lists a signed-out server\'s vaults with their status, never as the local lock (RS5)', async () => {
    fetch.mockImplementation(async (url: string) => url === '/api/vaults'
      ? [
          { id: 'notes', name: 'Notes', role: 'owner' },
          { id: 'dedibox~notes', name: 'Notes', role: 'read', server: { id: 'dedibox', name: 'Dedibox' }, status: 'signed-out' },
        ]
      : { mode: 'none', remotes: true })
    expect(await vaultIds()).toEqual(['notes', 'dedibox~notes'])
    expect(firstVaultId()).toBe('notes')
    expect(reload).not.toHaveBeenCalled()
  })
})
