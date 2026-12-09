import { describe, expect, it } from 'vitest'

import { attachmentApi, noteApi, notePath, vaultApi } from './useVaultRoute'

describe('vaultApi', () => {
  it('names the vault of every UI call', () => {
    expect(vaultApi('handbook', 'notes')).toBe('/api/notes?vault=handbook')
    expect(vaultApi('handbook', 'folders/a?recursive=1')).toBe('/api/folders/a?recursive=1&vault=handbook')
    expect(noteApi('my vault', 'guides/a#b')).toBe('/api/notes/guides/a%23b?vault=my%20vault')
    expect(attachmentApi('handbook', 'attachments/a b#1.png')).toBe('/api/attachments/attachments/a%20b%231.png?vault=handbook')
  })
})

describe('notePath', () => {
  it('keeps folder slashes', () => {
    expect(notePath('handbook', 'guides/onboarding')).toBe('/v/handbook/n/guides/onboarding')
  })

  it('encodes characters a URL would cut or misread', () => {
    expect(notePath('my vault', 'a#b/c?d/50%')).toBe('/v/my%20vault/n/a%23b/c%3Fd/50%25')
  })
})
