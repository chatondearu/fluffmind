import { describe, expect, it } from 'vitest'

import { canEditPage, decodePage, lineEnding, pageHash, PAGE_SANDBOX, saveRefusal } from './html-page'

describe('PAGE_SANDBOX', () => {
  it('is ADR-033\'s sandbox, without the app origin', () => {
    expect(PAGE_SANDBOX.split(' ')).toEqual(['allow-scripts', 'allow-forms', 'allow-downloads'])
  })
})

describe('canEditPage', () => {
  const server = { id: 's', name: 'S', origin: 'https://s.example' }
  it('is for a writer once the list is known, never a reader', () => {
    expect(canEditPage([{ id: 'a', role: 'write' }], 'a')).toBe(true)
    expect(canEditPage([{ id: 'a', role: 'owner' }], 'a')).toBe(true)
    expect(canEditPage([{ id: 'a', role: 'read' }], 'a')).toBe(false)
    expect(canEditPage([], 'a')).toBe(false)
    expect(canEditPage([{ id: 'a', role: 'write' }], 'b')).toBe(false)
  })

  it('needs a remote vault to be online', () => {
    const remote = { id: 's~a', role: 'write' as const, server }
    expect(canEditPage([{ ...remote, status: 'online' }], 's~a')).toBe(true)
    expect(canEditPage([{ ...remote, status: 'offline' }], 's~a')).toBe(false)
  })
})

describe('lineEnding', () => {
  it('names the one ending a page uses', () => {
    expect(lineEnding('a\nb\n')).toBe('\n')
    expect(lineEnding('a\r\nb\r\n')).toBe('\r\n')
    expect(lineEnding('a\rb\r')).toBe('\r')
    expect(lineEnding('one line')).toBe('\n')
  })

  it('is null for a mix, which is not edited', () => {
    expect(lineEnding('a\r\nb\nc')).toBeNull()
    expect(lineEnding('a\r\nb\rc')).toBeNull()
    expect(lineEnding('a\nb\rc')).toBeNull()
  })
})

describe('decodePage', () => {
  it('reads UTF-8 and drops the byte order mark', () => {
    const bytes = new Uint8Array([0xEF, 0xBB, 0xBF, 0x68, 0xC3, 0xA9]).buffer
    expect(decodePage(bytes)).toBe('hé')
  })

  it('refuses bytes that are not UTF-8', () => {
    expect(decodePage(new Uint8Array([0x68, 0xE9]).buffer)).toBeNull()
  })
})

describe('save answers', () => {
  it('reads the ETag as the hash', () => {
    expect(pageHash('"abc"')).toBe('abc')
    expect(pageHash('W/"abc"')).toBe('abc')
    expect(pageHash(null)).toBe('')
  })

  it('names each refusal', () => {
    expect(saveRefusal(409, 'gone')).toBe('gone')
    expect(saveRefusal(409, undefined)).toBe('conflict')
    expect(saveRefusal(413, undefined)).toBe('tooLarge')
    expect(saveRefusal(507, 'tree-limit')).toBe('treeLimit')
    expect(saveRefusal(500, undefined)).toBe('failed')
  })
})
