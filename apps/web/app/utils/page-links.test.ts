import { describe, expect, it } from 'vitest'

import { canShare, expiryValue, sortLinks } from './page-links'

describe('canShare', () => {
  const vaults = [
    { id: 'mine', role: 'owner' },
    { id: 'team', role: 'write' },
    { id: 'box~notes', role: 'owner', server: { id: 'box' } },
  ]
  const locked = { mode: 'password', lockEditable: true }

  it('is for an owner of a local vault only', () => {
    expect(canShare(vaults, locked, 'mine')).toBe(true)
    expect(canShare(vaults, locked, 'team')).toBe(false)
    expect(canShare(vaults, locked, 'box~notes')).toBe(false)
    expect(canShare(vaults, locked, 'gone')).toBe(false)
  })

  it('waits for the session and is never offered on an open instance', () => {
    expect(canShare(vaults, undefined, 'mine')).toBe(false)
    expect(canShare([], locked, 'mine')).toBe(false)
    expect(canShare(vaults, { mode: 'none', lockEditable: false }, 'mine')).toBe(false)
    expect(canShare(vaults, { mode: 'none', lockEditable: true }, 'mine')).toBe(true)
    expect(canShare(vaults, { mode: 'users' }, 'mine')).toBe(true)
  })

  it('is not offered in the Android app', () => {
    expect(canShare(vaults, { ...locked, android: true }, 'mine')).toBe(false)
  })
})

describe('expiryValue', () => {
  it('sends 1 to 30 days or the explicit never', () => {
    expect(expiryValue('days', '7')).toBe('7d')
    expect(expiryValue('days', ' 30 ')).toBe('30d')
    expect(expiryValue('never', '99')).toBe('never')
    for (const bad of ['', '0', '31', '1.5', '-1', '1e1', 'soon'])
      expect(expiryValue('days', bad)).toBeNull()
  })
})

describe('sortLinks', () => {
  it('lists the open page first', () => {
    const link = (id: string, path: string) => ({ id, path, createdAt: 0, expiresAt: null, active: true })
    const links = [link('1', 'b.html'), link('2', 'a.html'), link('3', 'b.html'), link('4', 'a.html')]
    expect(sortLinks(links, 'a.html').map(l => l.id)).toEqual(['2', '4', '1', '3'])
  })
})
