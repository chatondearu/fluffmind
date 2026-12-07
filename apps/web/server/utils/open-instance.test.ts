import { describe, expect, it } from 'vitest'
import { openInstanceReason } from './open-instance'

describe('openInstanceReason', () => {
  it('refuses the Coolify shape: container on 0.0.0.0 with a generated domain', () => {
    expect(openInstanceReason({ HOST: '0.0.0.0', SERVICE_FQDN_WEB_3000: 'notes.example.com' }, false))
      .toMatch(/non-loopback host \(0\.0\.0\.0\)/)
  })

  it('refuses a public URL even on a loopback bind', () => {
    expect(openInstanceReason({ HOST: '127.0.0.1', SERVICE_URL_WEB_3000: 'https://notes.example.com' }, false))
      .toMatch(/SERVICE_URL_WEB_3000/)
    expect(openInstanceReason({ HOST: '127.0.0.1', BETTER_AUTH_URL: 'https://notes.example.com' }, false))
      .toMatch(/BETTER_AUTH_URL/)
  })

  it('does not treat a 127.* hostname as loopback', () => {
    expect(openInstanceReason({ HOST: '127.notes.example.com' }, false)).toMatch(/non-loopback host/)
    expect(openInstanceReason({ HOST: '127.0.0.1', BETTER_AUTH_URL: 'https://127.notes.example.com' }, false))
      .toMatch(/BETTER_AUTH_URL/)
    expect(openInstanceReason({ HOST: '127.0.0.2' }, false)).toBeNull()
  })

  it('refuses a built server with no host (binds every interface)', () => {
    expect(openInstanceReason({}, false)).toMatch(/all interfaces/)
  })

  it('allows loopback: portable launcher, nuxi dev, localhost auth URL', () => {
    expect(openInstanceReason({ NITRO_HOST: '127.0.0.1', HOST: '127.0.0.1' }, false)).toBeNull()
    expect(openInstanceReason({ HOST: '::1' }, false)).toBeNull()
    expect(openInstanceReason({}, true)).toBeNull()
    expect(openInstanceReason({ HOST: 'localhost', BETTER_AUTH_URL: 'http://localhost:3000' }, false)).toBeNull()
  })

  it('allows an open instance on purpose with FLUFFMIND_ALLOW_OPEN=1', () => {
    expect(openInstanceReason({ HOST: '0.0.0.0', FLUFFMIND_ALLOW_OPEN: '1' }, false)).toBeNull()
  })
})
