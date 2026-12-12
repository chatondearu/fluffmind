import { describe, expect, it } from 'vitest'

import { attachmentApi, filePath, noteApi, notePath, tagPath, vaultApi } from './useVaultRoute'

describe('vaultApi', () => {
  it('names the vault of every UI call', () => {
    expect(vaultApi('handbook', 'notes')).toBe('/api/notes?vault=handbook')
    expect(vaultApi('handbook', 'folders/a?recursive=1')).toBe('/api/folders/a?recursive=1&vault=handbook')
    expect(noteApi('my vault', 'guides/a#b')).toBe('/api/notes/guides/a%23b?vault=my%20vault')
    expect(attachmentApi('handbook', 'attachments/a b#1.png')).toBe('/api/attachments/attachments/a%20b%231.png?vault=handbook')
  })

  it('keeps a remote vault id `<server>~<vault>` as it is (ADR-025 § 2)', () => {
    expect(vaultApi('dedibox~notes', 'notes')).toBe('/api/notes?vault=dedibox~notes')
    expect(noteApi('dedibox~notes', 'guides/a b')).toBe('/api/notes/guides/a%20b?vault=dedibox~notes')
  })
})

describe('tagPath', () => {
  it('names the vault, remote ones too', () => {
    expect(tagPath('handbook', 'to do')).toBe('/v/handbook/tag/to%20do')
    expect(tagPath('dedibox~notes', 'idea')).toBe('/v/dedibox~notes/tag/idea')
  })
})

describe('filePath', () => {
  it('keeps folder slashes and encodes each segment, remote vaults too', () => {
    expect(filePath('handbook', 'projects/attachments/a b#1.png')).toBe('/v/handbook/f/projects/attachments/a%20b%231.png')
    expect(filePath('dedibox~notes', 'doc.pdf')).toBe('/v/dedibox~notes/f/doc.pdf')
  })
})

describe('notePath', () => {
  it('keeps folder slashes', () => {
    expect(notePath('handbook', 'guides/onboarding')).toBe('/v/handbook/n/guides/onboarding')
  })

  it('encodes characters a URL would cut or misread', () => {
    expect(notePath('my vault', 'a#b/c?d/50%')).toBe('/v/my%20vault/n/a%23b/c%3Fd/50%25')
  })

  it('keeps a remote vault id readable', () => {
    expect(notePath('dedibox~notes', 'ideas/one')).toBe('/v/dedibox~notes/n/ideas/one')
  })
})
