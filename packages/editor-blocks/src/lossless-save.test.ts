import { describe, expect, it } from 'vitest'

import { createEmptyBlock, setBlockPlainText } from './block-text'
import { ensureTrailingSentinel, parseMarkdownToDocument, serializeDocument } from './document'
import { LOSSLESS_CORPUS } from './fixtures/lossless-corpus'
import type { BlockNode } from './types'

const load = (markdown: string) => parseMarkdownToDocument(markdown).blocks
const save = (blocks: BlockNode[]) => serializeDocument({ blocks })

/** Sets the plain text of the first block whose text is `from`. */
function edit(blocks: BlockNode[], from: string, to: string): BlockNode[] {
  const index = blocks.findIndex(block => serializeDocument({ blocks: [{ ...block, source: undefined }] }) === from)
  expect(index, `no block "${from}"`).toBeGreaterThanOrEqual(0)
  return blocks.map((block, i) => (i === index ? setBlockPlainText(block, to) : block))
}

describe('a save writes back what was not edited', () => {
  it.each(LOSSLESS_CORPUS)('%s: load → save with no edit is the same bytes', (_label, markdown) => {
    expect(save(load(markdown))).toBe(markdown)
    // The editor keeps an empty paragraph at the end to type into.
    expect(save(ensureTrailingSentinel(load(markdown)))).toBe(markdown)
  })

  it('keeps a node the editor does not model as a raw block with its exact source', () => {
    const blocks = load('<!-- c -->\n\n[r]: https://x\n\n[^1]: Note.\n')
    expect(blocks.map(block => [block.type, block.raw])).toEqual([
      ['fallback', '<!-- c -->'],
      ['fallback', '[r]: https://x'],
      ['fallback', '[^1]: Note.'],
    ])
  })

  it('edit one block: only that block\'s bytes change', () => {
    const markdown = 'Intro\n\n<!-- c -->\n\n| a |  b |\n|:--|--:|\n| 1 | 2 |\n\nUse [x][r].\r\n\n[r]: https://x\n'
    expect(save(edit(load(markdown), 'Intro', 'Hello'))).toBe(markdown.replace('Intro', 'Hello'))
    // A paragraph with a reference link keeps it when edited.
    expect(save(edit(load(markdown), 'Use [x][r].', 'Use [x][r] now.'))).toBe(markdown.replace('Use [x][r].', 'Use [x][r] now.'))
  })

  it('keeps a quote with a list or code whole and read-only', () => {
    const markdown = 'Intro\n\n> text\n>\n> - item\n> ```\n> code\n> ```\n\n> [!note] Hi\n> - a\n'
    const blocks = load(markdown)
    expect(blocks.map(block => block.type)).toEqual(['paragraph', 'fallback', 'fallback'])
    expect(blocks[1]!.raw).toBe('> text\n>\n> - item\n> ```\n> code\n> ```')
    expect(save(edit(blocks, 'Intro', 'Hello'))).toBe(markdown.replace('Intro', 'Hello'))
  })

  it('an edited quote keeps the inline HTML of its lines without a second `>`', () => {
    const markdown = '> a <span\n> class="x">b</span>\n'
    const blocks = load(markdown)
    expect(save(blocks)).toBe(markdown)
    const edited = { ...blocks[0]!, inlines: [...blocks[0]!.inlines!, { type: 'text' as const, value: '!' }] }
    expect(save([edited])).toBe('> a <span\n> class="x">b</span>!\n')
  })

  it('keeps the spacing around an edited block, not around one whose type changed', () => {
    const blocks = load('# T\nfoo\n')
    expect(save(edit(blocks, 'foo', 'bar'))).toBe('# T\nbar\n')
    expect(save([{ ...blocks[0]!, type: 'paragraph' }, blocks[1]!])).toBe('T\n\nfoo\n')
  })

  it('keeps CRLF line endings around and inside an edited block', () => {
    const markdown = 'A\r\n\r\nB\r\n\r\nC\r\n'
    expect(save(edit(load(markdown), 'B', 'B1\nB2'))).toBe('A\r\n\r\nB1\r\nB2\r\n\r\nC\r\n')
  })

  it('removes, adds and moves blocks without touching the others', () => {
    const blocks = load('A\n\n<!-- c -->\n\nC\n')
    expect(save([blocks[0]!, blocks[2]!])).toBe('A\n\nC\n')
    expect(save([...blocks, setBlockPlainText(createEmptyBlock('paragraph'), 'D')])).toBe('A\n\n<!-- c -->\n\nC\n\nD\n')
    expect(save([blocks[2]!, blocks[0]!, blocks[1]!])).toBe('C\n\nA\n\n<!-- c -->\n')
  })

  it('writes a list anew as one list when an item is added or edited', () => {
    const blocks = load('* a\n* b\n\nAfter\n')
    const item = setBlockPlainText(createEmptyBlock('bulletList'), 'c')
    expect(save([blocks[0]!, blocks[1]!, item, blocks[2]!])).toBe('- a\n- b\n- c\n\nAfter\n')
    expect(save(edit(blocks, '- b', 'b2'))).toBe('- a\n- b2\n\nAfter\n')
    expect(save(blocks)).toBe('* a\n* b\n\nAfter\n')
  })

  it('a block edited back to what it was writes its source again', () => {
    const blocks = load('_em_ text\n')
    expect(save(edit(blocks, '*em* text', 'x'))).toBe('x\n')
    expect(save(edit(edit(blocks, '*em* text', 'x'), 'x', '*em* text'))).toBe('_em_ text\n')
  })
})
