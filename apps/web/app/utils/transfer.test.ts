import { describe, expect, it } from 'vitest'

import en from '../../i18n/en.json'
import fr from '../../i18n/fr.json'
import { entryReason, exportUrl, importUrl, transferRefusal } from './transfer'

function message(messages: object, key: string): unknown {
  return key.split('.').reduce<unknown>((node, part) => (node as Record<string, unknown> | undefined)?.[part], messages)
}

describe('vault transfer', () => {
  it('names the vault in the path', () => {
    expect(exportUrl('notes')).toBe('/api/vaults/notes/export')
    expect(importUrl('a b')).toBe('/api/vaults/a%20b/import')
  })

  it('has an English and a French sentence for every reason', () => {
    const entries = ['unsafe-path', 'symlink', 'special', 'hidden', 'outside-roots', 'too-large', 'not-a-folder', 'symlinked-folder', 'bad-name', 'unreadable', 'name-taken', 'write-failed']
    const refusals = [
      ...['too-large', 'too-many', 'file-too-large'].map(reason => transferRefusal({ data: { reason } }, 'export')),
      ...['too-large', 'too-many', 'tree-limit'].map(reason => transferRefusal({ data: { reason } }, 'import')),
      transferRefusal({ statusCode: 400 }, 'import'),
      transferRefusal({ statusCode: 500 }, 'import'),
      transferRefusal(new Error('offline'), 'export'),
    ]
    for (const key of [...entries.map(entryReason), ...refusals.map(r => r.key)]) {
      expect(message(en, key), key).toBeTypeOf('string')
      expect(message(fr, key), key).toBeTypeOf('string')
    }
  })

  it('reads an unknown entry reason as not written', () => {
    expect(entryReason('new-one')).toBe('settings.vault.transfer.reason.write-failed')
  })

  it('keeps the binary\'s message, which names the file', () => {
    expect(transferRefusal({ data: { reason: 'file-too-large', error: 'a.bin' } }, 'export'))
      .toEqual({ key: 'settings.vault.transfer.exportRefused.file-too-large', detail: 'a.bin' })
  })
})
