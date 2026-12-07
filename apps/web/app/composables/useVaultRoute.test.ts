import { describe, expect, it } from 'vitest'

import { notePath } from './useVaultRoute'

describe('notePath', () => {
  it('keeps folder slashes', () => {
    expect(notePath('handbook', 'guides/onboarding')).toBe('/v/handbook/n/guides/onboarding')
  })

  it('encodes characters a URL would cut or misread', () => {
    expect(notePath('my vault', 'a#b/c?d/50%')).toBe('/v/my%20vault/n/a%23b/c%3Fd/50%25')
  })
})
