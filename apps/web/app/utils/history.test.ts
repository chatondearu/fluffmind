import { describe, expect, it } from 'vitest'

import { customDays, groupByDay, hasHistory, parseVia, type VersionSummary } from './history'

const version = (id: number, date: Date): VersionSummary => ({ id, at: date.getTime() / 1000, author: null, via: 'web', size: 1, hash: 'h', label: null })

describe('groupByDay', () => {
  it('groups by local day, naming today and yesterday', () => {
    const now = new Date(2026, 2, 1, 9, 0)
    const groups = groupByDay([
      version(4, new Date(2026, 2, 1, 8, 0)),
      version(3, new Date(2026, 2, 1, 0, 0)),
      version(2, new Date(2026, 1, 28, 23, 59)),
      version(1, new Date(2025, 2, 1, 9, 0)),
    ], now)
    expect(groups.map(g => [g.day, g.relative, g.versions.map(v => v.id)])).toEqual([
      ['2026-03-01', 'today', [4, 3]],
      ['2026-02-28', 'yesterday', [2]],
      ['2025-03-01', null, [1]],
    ])
  })

  it('is empty without versions', () => {
    expect(groupByDay([])).toEqual([])
  })
})

describe('parseVia', () => {
  it.each([
    ['web', 'web', ''],
    ['outside', 'outside', ''],
    ['agent cli@host', 'agent', 'cli@host'],
    ['device FluffMind app on box', 'device', 'FluffMind app on box'],
    ['sync nas', 'sync', 'nas'],
  ])('%s', (via, kind, name) => {
    expect(parseVia(via)).toEqual({ kind, name })
  })
})

describe('hasHistory', () => {
  const server = { id: 's', name: 'S' }
  it('is true locally, and on a remote only when it says so', () => {
    expect(hasHistory({})).toBe(true)
    expect(hasHistory({ server })).toBe(false)
    expect(hasHistory({ server: { ...server, history: true } })).toBe(true)
  })
})

describe('customDays', () => {
  it.each([['45', 45], [' 7 ', 7], ['0', null], ['-1', null], ['1.5', null], ['', null], ['9999999999', null]])('%j', (input, days) => {
    expect(customDays(input)).toBe(days)
  })
})
