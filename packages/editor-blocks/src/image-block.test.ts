import { describe, expect, it } from 'vitest'

import { imageBlockKey, imageBlockName } from './image-block'
import { blockMenuCommands, filterSlashCommands } from './slash-commands'

const key = (k: string, mods: Partial<Record<'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey', boolean>> = {}) =>
  ({ key: k, metaKey: false, ctrlKey: false, altKey: false, shiftKey: false, ...mods })

describe('imageBlockKey', () => {
  it('from the root: ⌘/ menu, Enter a line below, ↑ / ↓ the neighbours, Backspace / Delete the block', () => {
    expect(imageBlockKey(key('/', { metaKey: true }), true)).toBe('menu')
    expect(imageBlockKey(key('/', { ctrlKey: true }), true)).toBe('menu')
    expect(imageBlockKey(key('Enter'), true)).toBe('enter')
    expect(imageBlockKey(key('ArrowUp'), true)).toBe('up')
    expect(imageBlockKey(key('ArrowDown'), true)).toBe('down')
    expect(imageBlockKey(key('Backspace'), true)).toBe('delete')
    expect(imageBlockKey(key('Delete'), true)).toBe('delete')
  })

  it('in a field: ⌘/ and Enter as before; arrows and deletion stay the field\'s', () => {
    expect(imageBlockKey(key('/', { metaKey: true }), false)).toBe('menu')
    expect(imageBlockKey(key('Enter'), false)).toBe('enter')
    expect(imageBlockKey(key('ArrowUp'), false)).toBeNull()
    expect(imageBlockKey(key('Backspace'), false)).toBeNull()
  })

  it('leaves shortcuts and other keys alone', () => {
    expect(imageBlockKey(key('Enter', { shiftKey: true }), true)).toBeNull()
    expect(imageBlockKey(key('/', { metaKey: true, altKey: true }), true)).toBeNull()
    expect(imageBlockKey(key('ArrowDown', { shiftKey: true }), true)).toBeNull()
    expect(imageBlockKey(key('Backspace', { metaKey: true }), true)).toBeNull()
    expect(imageBlockKey(key('a'), true)).toBeNull()
    expect(imageBlockKey(key('Tab'), true)).toBeNull()
  })
})

describe('imageBlockName', () => {
  it('is the alt text, else the file name', () => {
    expect(imageBlockName('../attachments/photo.png', ' A cat ')).toBe('A cat')
    expect(imageBlockName('../attachments/my%20photo.png', '')).toBe('my photo.png')
    expect(imageBlockName('diagram.png|300', '')).toBe('diagram.png')
    expect(imageBlockName('https://x.test/a/b.png?w=2#top', '')).toBe('b.png')
    expect(imageBlockName('bad%E0.png', '')).toBe('bad%E0.png')
    expect(imageBlockName('  ', '')).toBe('')
  })
})

describe('blockMenuCommands', () => {
  const list = filterSlashCommands('', k => k, 'block')

  it('starts with Edit for an image block', () => {
    const commands = blockMenuCommands(list, { edit: true, convertible: true, deleteFile: true })
    expect(commands[0]).toBe('edit')
    expect(commands.slice(-2)).toEqual(['deleteFile', 'delete'])
    expect(commands).toHaveLength(list.length + 3)
  })

  it('has no Edit otherwise, and no Turn into for a block that would lose content', () => {
    expect(blockMenuCommands(list, { edit: false, convertible: true, deleteFile: false })).toEqual([...list, 'delete'])
    expect(blockMenuCommands(list, { edit: false, convertible: false, deleteFile: false })).toEqual(['delete'])
  })
})
