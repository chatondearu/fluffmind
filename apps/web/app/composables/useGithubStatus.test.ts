import { describe, expect, it, vi } from 'vitest'

import type { GithubStatus } from './useGithubStatus'

// Nuxt auto-import, stubbed before the module loads.
const fetch = vi.fn()
vi.stubGlobal('$fetch', fetch)

const { canClaimWriter, fetchGithubStatus, foreignWriter, writerSummary } = await import('./useGithubStatus')

const other = { instance: 'b', label: 'laptop-b', since: '2026-12-15T10:00:00.000Z', ours: false }

describe('a vault\'s branch writer (ADR-034 § 5)', () => {
  it('keeps a Git sync vault without GitHub, drops a plain one', async () => {
    const gitSync: GithubStatus = { remote: null, snapshot: { mode: 'sync', status: 'foreign-writer', writer: other } }
    fetch.mockResolvedValueOnce(gitSync)
    expect(await fetchGithubStatus('v')).toEqual(gitSync)
    fetch.mockResolvedValueOnce({ remote: null })
    expect(await fetchGithubStatus('v')).toBeNull()
    fetch.mockRejectedValueOnce(new Error('403'))
    expect(await fetchGithubStatus('v')).toBeNull()
  })

  it('offers Claim where snapshots push and another instance (or nobody) writes', () => {
    const status = (mode: string, writer?: typeof other): GithubStatus =>
      ({ remote: null, snapshot: { mode, status: 'clean', writer } })
    expect(canClaimWriter(status('sync'))).toBe(true)
    expect(canClaimWriter(status('sync', other))).toBe(true)
    expect(canClaimWriter(status('sync', { ...other, ours: true }))).toBe(false)
    expect(canClaimWriter(status('commit'))).toBe(false)
    expect(canClaimWriter(null)).toBe(false)
    expect(foreignWriter(status('sync', other))).toEqual(other)
    expect(foreignWriter(status('sync', { ...other, ours: true }))).toBeNull()
  })

  it('words the writer, an unreadable marker included', () => {
    const t = (key: string, values?: Record<string, string>) => values ? `${key} ${JSON.stringify(values)}` : key
    expect(writerSummary(undefined, t, 'en')).toBe('settings.vault.github.writerNone')
    expect(writerSummary({ ...other, ours: true }, t, 'en')).toBe('settings.vault.github.writerOurs')
    expect(writerSummary({ instance: '', label: '', since: '', ours: false }, t, 'en'))
      .toBe('settings.vault.github.writerOther {"name":"settings.vault.github.anotherInstance","since":"?"}')
    expect(writerSummary({ ...other, since: 'not a date' }, t, 'en')).toContain('"name":"laptop-b","since":"?"')
  })
})
