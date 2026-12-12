import { describe, expect, it } from 'vitest'
import { createI18n } from 'vue-i18n'

import en from '../../i18n/en.json'
import fr from '../../i18n/fr.json'
import { moveSummary, refusal, REFUSALS, rowMenu, SKIP_REASONS, vaultRights } from './tree-menu'

// A `t` that shows the key and its parameters, plural count first.
const t = (key: string, params: Record<string, unknown> = {}, n?: number) =>
  `${key}${n === undefined ? '' : `#${n}`}${Object.keys(params).length ? JSON.stringify(params) : ''}`

describe('vaultRights', () => {
  const server = { id: 'dedibox', name: 'Dedibox' }

  it('lets writers write, and move only where links follow (owner Q1)', () => {
    expect(vaultRights({ role: 'owner' })).toEqual({ write: true, move: true })
    expect(vaultRights({ role: 'write' })).toEqual({ write: true, move: true })
    expect(vaultRights({ role: 'read' })).toEqual({ write: false, move: false })
    expect(vaultRights({ role: 'write', server: { ...server, relink: true }, status: 'online' })).toEqual({ write: true, move: true })
    expect(vaultRights({ role: 'write', server, status: 'online' })).toEqual({ write: true, move: false })
    expect(vaultRights({ role: 'owner', server: { ...server, relink: true }, status: 'offline' })).toEqual({ write: false, move: false })
    expect(vaultRights({ role: 'read', server: { ...server, relink: true }, status: 'online' })).toEqual({ write: false, move: false })
  })
})

describe('rowMenu', () => {
  const all = { write: true, move: true }

  it('gives a writer\'s note row the D1a items', () => {
    expect(rowMenu('note', all)).toEqual(['newTab', 'split', 'copyLink', 'markdown', 'pin', 'separator', 'move', 'rename', 'delete'])
    expect(rowMenu('note', all, { pinned: true, attach: true })[0]).toBe('attach')
    expect(rowMenu('note', all, { pinned: true })).toContain('unpin')
  })

  it('gives a reader only what writes nothing, and no folder menu', () => {
    expect(rowMenu('note', { write: false, move: false })).toEqual(['newTab', 'split', 'copyLink', 'markdown', 'pin'])
    expect(rowMenu('folder', { write: false, move: false })).toEqual([])
  })

  it('keeps New here and Delete on a remote that does not rewrite links', () => {
    expect(rowMenu('folder', all)).toEqual(['newNote', 'newFolder', 'separator', 'move', 'rename', 'delete'])
    expect(rowMenu('folder', { write: true, move: false })).toEqual(['newNote', 'newFolder', 'separator', 'delete'])
    expect(rowMenu('root', all)).toEqual(['newNote', 'newFolder'])
    expect(rowMenu('root', { write: false, move: false })).toEqual([])
    expect(rowMenu('note', { write: true, move: false }).slice(-2)).toEqual(['separator', 'delete'])
  })
})

describe('moveSummary', () => {
  it('says where the item went', () => {
    expect(moveSummary('archive', undefined, t)).toBe('tree.moved{"folder":"archive"}')
    expect(moveSummary('archive', { notes: 0, links: 0, skipped: [] }, t)).toBe('tree.moved{"folder":"archive"}')
  })

  it('counts the links and notes rewritten (collateral included, Q5)', () => {
    expect(moveSummary('a', { notes: 2, links: 5, skipped: [] }, t))
      .toBe('tree.moved{"folder":"a"} tree.linksUpdated{"links":"tree.links#5{\\"n\\":5}","notes":"tree.notes#2{\\"n\\":2}"}')
  })

  it('names the notes left, with why, and counts the rest', () => {
    const skipped = [
      { id: 'x/one', reason: 'not-utf8' },
      { id: 'two', reason: 'frontmatter-style' },
      { id: 'three', reason: 'something-new' },
      { id: 'four', reason: 'changed' },
    ]
    const text = moveSummary('a', { notes: 0, links: 0, skipped }, t)
    expect(text).toContain('tree.notUpdated')
    expect(text).toContain('tree.notes#4')
    expect(text).toContain('{\\"name\\":\\"one\\",\\"reason\\":\\"tree.skipped.not-utf8\\"}')
    // A reason this app does not know yet shows as the binary wrote it.
    expect(text).toContain('{\\"name\\":\\"three\\",\\"reason\\":\\"something-new\\"}')
    expect(text).not.toContain('four')
    expect(text).toContain('tree.more{\\"n\\":1}')
  })
})

describe('refusal', () => {
  const params = { name: 'n', folder: 'f' }

  it('names each refusal the binary gives a reason for', () => {
    for (const reason of ['exists', 'into-itself', 'hidden', 'too-large', 'too-slow', 'unknown-files', 'gone'])
      expect(refusal({ statusCode: 409, data: { reason } }, t, params)).toBe(`tree.refused.${reason}{"name":"n","folder":"f"}`)
  })

  it('leaves the rest to the caller', () => {
    expect(refusal({ statusCode: 502, data: { reason: 'offline', server: { id: 's' } } }, t, params)).toBeNull()
    expect(refusal({ statusCode: 400, data: { error: 'x' } }, t, params)).toBeNull()
    expect(refusal(null, t, params)).toBeNull()
  })
})

describe('the sentences, as vue-i18n renders them', () => {
  const i18n = createI18n({ legacy: false, locale: 'en', messages: { en, fr }, missingWarn: false, fallbackWarn: false })
  const real = i18n.global.t as unknown as Parameters<typeof moveSummary>[2]

  it('keeps a literal "|" (vue-i18n reads a bare one as a plural separator)', () => {
    expect(real('tree.skipped.wikilink-chars')).toBe('the new path holds # | [ ] or ^')
    i18n.global.locale.value = 'fr'
    expect(real('tree.skipped.wikilink-chars')).toBe('le nouveau chemin contient # | [ ] ou ^')
    i18n.global.locale.value = 'en'
  })

  it('names every reason and refusal the binary gives, in English and French', () => {
    for (const locale of ['en', 'fr'] as const) {
      i18n.global.locale.value = locale
      for (const reason of SKIP_REASONS) expect(real(`tree.skipped.${reason}`), reason).not.toMatch(/^tree\.|^$/)
      for (const reason of REFUSALS) expect(real(`tree.refused.${reason}`, { name: 'n', folder: 'f' }), reason).not.toMatch(/^tree\.|^$/)
    }
    i18n.global.locale.value = 'en'
  })

  it('reads as a whole sentence', () => {
    expect(moveSummary('archive', { notes: 2, links: 3, skipped: [{ id: 'a/b', reason: 'wikilink-chars' }] }, real))
      .toBe('Moved to archive. 3 links updated in 2 notes. 1 note not updated: b (the new path holds # | [ ] or ^).')
  })
})
