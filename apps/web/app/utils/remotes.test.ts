import { describe, expect, it, vi } from 'vitest'

// Nuxt auto-import, stubbed before the module loads.
const fetch = vi.fn()
vi.stubGlobal('$fetch', fetch)

const { groupVaults, localSessionEnded, refusedMessage, remoteFailure, signInError, statusDot, statusKey } = await import('./remotes')

const dedibox = { id: 'dedibox', name: 'Dedibox', origin: 'https://notes.example.org' }
const lab = { id: 'lab', name: 'Lab' }

describe('groupVaults', () => {
  it('lists this computer first, then one group per server in list order', () => {
    const groups = groupVaults([
      { id: 'notes' },
      { id: 'dedibox~notes', server: dedibox, status: 'online' as const },
      { id: 'lab~a', server: lab, status: 'offline' as const },
      { id: 'work' },
      { id: 'dedibox~team', server: dedibox, status: 'online' as const },
    ])
    expect(groups.map(g => [g.server?.id ?? null, g.status, g.vaults.map(v => v.id)])).toEqual([
      [null, undefined, ['notes', 'work']],
      ['dedibox', 'online', ['dedibox~notes', 'dedibox~team']],
      ['lab', 'offline', ['lab~a']],
    ])
  })

  it('has no empty group: a single group without remotes keeps the plain switcher', () => {
    expect(groupVaults([{ id: 'notes' }]).map(g => g.server)).toEqual([null])
    expect(groupVaults([{ id: 'lab~a', server: lab, status: 'online' as const }]).map(g => g.server?.id)).toEqual(['lab'])
  })
})

describe('status labels', () => {
  it('gives each status its dot and words', () => {
    expect(['online', 'offline', 'signed-out', 'incompatible'].map(s => statusDot(s as never)))
      .toEqual(['dot-ok', 'dot-off', 'dot-warn', 'dot-error'])
    expect(statusKey('signed-out')).toBe('remotes.status.signed-out')
    expect(statusKey(undefined)).toBe('remotes.status.offline')
  })
})

describe('remoteFailure', () => {
  const failure = (statusCode: number, data: unknown) => Object.assign(new Error('x'), { statusCode, data })

  it('reads a relayed call\'s 502 as the remote\'s state, never the local lock', () => {
    expect(remoteFailure(failure(502, { reason: 'signed-out', server: { id: 'dedibox', name: 'Dedibox' } })))
      .toEqual({ reason: 'signed-out', server: { id: 'dedibox', name: 'Dedibox' } })
    expect(remoteFailure(failure(502, { reason: 'incompatible', server: dedibox }))?.reason).toBe('incompatible')
    expect(remoteFailure(failure(502, { reason: 'redirect', server: dedibox }))?.reason).toBe('sso')
    for (const reason of ['offline', 'timeout', 'too-large'])
      expect(remoteFailure(failure(502, { reason, server: dedibox }))?.reason).toBe('offline')
  })

  it('is null for anything that is not a remote\'s 502', () => {
    expect(remoteFailure(failure(401, { error: 'Unauthorized' }))).toBeNull()
    expect(remoteFailure(failure(404, { error: 'Not found' }))).toBeNull()
    expect(remoteFailure(failure(502, { error: 'Bad gateway' }))).toBeNull()
    expect(remoteFailure(failure(502, null))).toBeNull()
    expect(remoteFailure(new Error('network'))).toBeNull()
    expect(remoteFailure(null)).toBeNull()
  })

  it('says a refused write never reached the server (RS6)', () => {
    const t = (key: string, params: Record<string, string>) => `${key}(${Object.values(params).join(',')})`
    expect(refusedMessage(failure(502, { reason: 'offline', server: dedibox }), t))
      .toBe('remotes.refused(remotes.unavailable.offline.title(Dedibox))')
    expect(refusedMessage(failure(409, { error: 'exists' }), t)).toBeNull()
  })
})

describe('signInError', () => {
  const refusal = (statusCode: number, data: unknown) => ({ statusCode, data })

  it('reads a 401 as the remote refusing the secret, with the attempts left', () => {
    expect(signInError(refusal(401, { error: 'Wrong password', attemptsLeft: 4 }))).toEqual({ kind: 'wrong', attemptsLeft: 4 })
    expect(signInError(refusal(401, { error: 'Wrong password' }))).toEqual({ kind: 'wrong' })
  })

  it('counts down a lockout', () => {
    expect(signInError(refusal(429, { error: 'Too many', retryAfter: 60 }))).toEqual({ kind: 'wait', seconds: 60 })
    expect(signInError(refusal(429, {}))).toEqual({ kind: 'wait', seconds: 30 })
  })

  it('tells what about the server is wrong', () => {
    expect(signInError(refusal(400, { reason: 'email', error: 'x' }))).toEqual({ kind: 'email' })
    expect(signInError(refusal(409, { error: 'already' }))).toEqual({ kind: 'taken' })
    for (const reason of ['offline', 'sso', 'incompatible', 'no-lock', 'not-fluffmind'] as const)
      expect(signInError(refusal(502, { reason, error: 'x' }))).toEqual({ kind: 'url', reason })
    expect(signInError(refusal(400, { error: 'Bad URL' }))).toEqual({ kind: 'other', message: 'Bad URL' })
    expect(signInError(new Error('network'))).toEqual({ kind: 'other' })
  })
})

describe('localSessionEnded', () => {
  it('tells a wrong remote secret from this app\'s own session ending', async () => {
    // The local session still answers: the 401 was the remote's.
    fetch.mockResolvedValueOnce({ mode: 'none' })
    expect(await localSessionEnded()).toBe(false)
    // The local session check is refused too: this app was locked meanwhile.
    fetch.mockRejectedValueOnce(Object.assign(new Error('Unauthorized'), { statusCode: 401 }))
    expect(await localSessionEnded()).toBe(true)
    // A network error proves nothing about the session.
    fetch.mockRejectedValueOnce(new Error('network'))
    expect(await localSessionEnded()).toBe(false)
    expect(fetch).toHaveBeenCalledWith('/api/session')
  })
})
