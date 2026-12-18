import { describe, expect, it } from 'vitest'
import type { AgentService, CliPath } from './settings'
import { cliHelp, cliRefusal, device, filterPeople, identityErrors, isoDay, parseRoots, pickVault, serviceHelp, serviceSettled, span, toMillis, vaultsOfTeam } from './settings'

describe('identityErrors', () => {
  it('accepts both empty or a name and a local@domain', () => {
    expect(identityErrors('', ' ')).toEqual({ name: false, email: false })
    expect(identityErrors(' Ada ', '1+ada@users.noreply.github.com ')).toEqual({ name: false, email: false })
  })
  it('points at the field the binary would refuse', () => {
    expect(identityErrors('Ada', '')).toEqual({ name: false, email: true })
    expect(identityErrors('', 'a@b')).toEqual({ name: true, email: false })
    expect(identityErrors('A <x>', 'a@b@c')).toEqual({ name: true, email: true })
    expect(identityErrors('...', 'a b@c')).toEqual({ name: true, email: true })
    expect(identityErrors('a'.repeat(101), 'a@b\n')).toEqual({ name: true, email: true })
  })
})

describe('toMillis', () => {
  it('reads unix seconds and ISO strings', () => {
    expect(toMillis(1_700_000_000)).toBe(1_700_000_000_000)
    expect(toMillis('2026-11-30T00:00:00Z')).toBe(Date.UTC(2026, 10, 30))
    expect(toMillis(null)).toBeNull()
    expect(toMillis('not a date')).toBeNull()
  })
})

describe('span', () => {
  const t = 1_000_000_000_000
  it('rounds to the largest unit', () => {
    expect(span(t, t + 30_000)).toEqual({ unit: 'now' })
    expect(span(t, t + 5 * 60_000)).toEqual({ unit: 'min', n: 5 })
    expect(span(t, t + 3 * 3_600_000)).toEqual({ unit: 'h', n: 3 })
    // An invitation created a moment ago for 144 h still reads "6 d".
    expect(span(t, t + 144 * 3_600_000 - 5_000)).toEqual({ unit: 'd', n: 6 })
    expect(span(t + 2 * 86_400_000, t)).toEqual({ unit: 'd', n: 2 })
  })
  it('formats days', () => {
    expect(isoDay(Date.UTC(2026, 10, 30, 23))).toBe('2026-11-30')
  })
})

describe('device', () => {
  it('names browser and system', () => {
    expect(device('Mozilla/5.0 (X11; Linux x86_64; rv:120.0) Gecko/20100101 Firefox/120.0')).toEqual({ browser: 'Firefox', os: 'Linux' })
    expect(device('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36')).toEqual({ browser: 'Chrome', os: 'macOS' })
    expect(device('Mozilla/5.0 (Windows NT 10.0) AppleWebKit/537.36 Chrome/131.0 Safari/537.36 Edg/131.0')).toEqual({ browser: 'Edge', os: 'Windows' })
    expect(device('Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 Version/17.0 Mobile/15E148 Safari/604.1')).toEqual({ browser: 'Safari', os: 'iOS' })
    expect(device('Mozilla/5.0 (Linux; Android 14) Chrome/131.0 Mobile Safari/537.36')).toEqual({ browser: 'Chrome', os: 'Android' })
    expect(device(null)).toEqual({ browser: null, os: null })
  })
})

describe('filterPeople', () => {
  const people = [{ name: 'Grace Hopper', email: 'grace@example.org' }, { name: 'Linus T.', email: 'linus@example.org' }]
  it('matches name or email, any case', () => {
    expect(filterPeople(people, 'GRACE')).toEqual([people[0]])
    expect(filterPeople(people, 'linus@')).toEqual([people[1]])
    expect(filterPeople(people, '  ')).toEqual(people)
  })
})

describe('parseRoots', () => {
  it('splits on commas', () => {
    expect(parseRoots(' foam, docs ,,')).toEqual(['foam', 'docs'])
    expect(parseRoots('')).toEqual([])
  })
})

describe('pickVault', () => {
  it('takes the first visible candidate', () => {
    expect(pickVault(['handbook', 'archive'], ['default', 'archive'])).toBe('archive')
    expect(pickVault(['handbook'], [null, 'gone'])).toBe('handbook')
    expect(pickVault([], ['x'])).toBeNull()
  })
})

describe('agent service', () => {
  const off: AgentService = { on: false, managedBy: null, state: 'stopped', binary: '/a/fluffmind', homebrew: false }
  const ours = (state: AgentService['state'], more: Partial<AgentService> = {}): AgentService =>
    ({ on: true, managedBy: 'fluffmind', state, binary: '/a/fluffmind', homebrew: false, ...more })

  it('words each state', () => {
    expect(serviceHelp(off)).toBe('off')
    expect(serviceHelp(ours('running'))).toBe('running')
    expect(serviceHelp(ours('stopped'))).toBe('stopped')
    expect(serviceHelp(ours('broken'))).toBe('broken')
    expect(serviceHelp(ours('broken', { binary: null }))).toBe('unreadable')
    expect(serviceHelp(ours('broken', { homebrew: true }))).toBe('both')
    expect(serviceHelp({ on: true, managedBy: 'homebrew', state: 'running', binary: null, homebrew: true })).toBe('homebrew')
  })

  it('waits for the server the switch hands over to', () => {
    expect(serviceSettled(true, null)).toBe('wait')
    expect(serviceSettled(true, ours('stopped'))).toBe('wait')
    expect(serviceSettled(true, ours('running'))).toBe('done')
    expect(serviceSettled(true, ours('broken'))).toBe('done')
    expect(serviceSettled(true, off)).toBe('failed')
    expect(serviceSettled(false, null)).toBe('wait')
    expect(serviceSettled(false, ours('running'))).toBe('wait')
    expect(serviceSettled(false, off)).toBe('done')
  })
})

describe('cliHelp', () => {
  const status = (more: Partial<CliPath>): CliPath =>
    ({ installed: false, removable: false, taken: false, path: '/h/.local/bin/fluffmind', onPath: true, lines: null, ...more })

  it('words each state', () => {
    expect(cliHelp(status({}))).toBe('off')
    expect(cliHelp(status({ taken: true }))).toBe('taken')
    expect(cliHelp(status({ installed: true }))).toBe('installed')
    expect(cliHelp(status({ installed: true, onPath: false, lines: [{ shell: 'fish', line: 'fish_add_path x' }] }))).toBe('linked')
  })

  it('words each refusal', () => {
    expect(cliRefusal('exists')).toBe('settings.agents.cli.exists')
    expect(cliRefusal('temporary')).toBe('settings.agents.cli.temporary')
    expect(cliRefusal('not-ours')).toBe('settings.agents.cli.notOurs')
    expect(cliRefusal('path-too-long')).toBe('settings.agents.cli.pathTooLong')
    expect(cliRefusal('other')).toBeNull()
    expect(cliRefusal(undefined)).toBeNull()
  })
})

describe('vaultsOfTeam', () => {
  it('lists the vaults granting the team, in vault order', () => {
    const grants = { archive: { teams: [{ id: 1 }] }, handbook: { teams: [{ id: 1 }, { id: 2 }] } }
    expect(vaultsOfTeam(1, grants, ['handbook', 'neomind', 'archive'])).toEqual(['handbook', 'archive'])
    expect(vaultsOfTeam(3, grants, ['handbook'])).toEqual([])
  })
})
