import { describe, expect, it } from 'vitest'

import { promoteBlockFromMarkdown } from './block-markdown'
import { blockPlainText, createEmptyBlock, setBlockPlainText } from './block-text'
import { blocksToMarkdown } from './blocks-to-markdown'
import { calloutColor, calloutType, parseCalloutHead } from './callouts'
import { parseMarkdownToDocument, serializeDocument } from './document'
import { CALLOUT_KINDS } from './fixtures/lossless-corpus'
import { canConvert, convertBlock, lineToBlock, splitLine } from './line-block'
import type { BlockNode } from './types'

const load = (markdown: string) => parseMarkdownToDocument(markdown).blocks
const save = (blocks: BlockNode[]) => serializeDocument({ blocks })
const shape = (blocks: BlockNode[]): unknown[] => blocks.map(block =>
  block.children && block.type === 'callout' ? [block.type, block.calloutKind ?? null, shape(block.children)] : block.type)

/** `blocks` with the block at `path` (child indexes through callouts) replaced by `edit(block)`. */
function at(blocks: BlockNode[], path: number[], edit: (block: BlockNode) => BlockNode | null): BlockNode[] {
  const [i, ...rest] = path
  return blocks.flatMap((block, k) => {
    if (k !== i) return [block]
    if (!rest.length) return edit(block) ?? []
    return [{ ...block, children: at(block.children!, rest, edit) }]
  })
}
const text = (to: string) => (block: BlockNode) => setBlockPlainText(block, to)

describe('callout header', () => {
  it('reads type, fold marker and title as written', () => {
    expect(parseCalloutHead('[!note]')).toEqual({ kind: 'note', fold: '', title: '' })
    expect(parseCalloutHead('[!FAQ]- Why **not**? ')).toEqual({ kind: 'FAQ', fold: '-', title: 'Why **not**?' })
    expect(parseCalloutHead('[!my-type]+ x')).toEqual({ kind: 'my-type', fold: '+', title: 'x' })
    expect(parseCalloutHead('[!note]x')).toBeNull()
    expect(parseCalloutHead('[note]')).toBeNull()
  })

  it('maps every Obsidian type and alias to its look; unknown looks like a note', () => {
    expect(CALLOUT_KINDS.map(kind => calloutType(kind.toUpperCase()))).toEqual([
      'note', 'abstract', 'abstract', 'abstract', 'info', 'todo', 'tip', 'tip', 'tip', 'success', 'success', 'success',
      'question', 'question', 'question', 'warning', 'warning', 'warning', 'failure', 'failure', 'failure', 'danger',
      'danger', 'bug', 'example', 'quote', 'quote',
    ])
    expect(calloutType('whatever')).toBe('note')
    expect([calloutColor('tip'), calloutColor('warning'), calloutColor('error'), calloutColor('cite')])
      .toEqual(['green', 'orange', 'red', 'gray'])
  })
})

describe('callouts and rich quotes are container blocks', () => {
  it('reads a callout as type, fold, title and child blocks', () => {
    const [callout] = load('> [!warning]- **Careful** now\n> first line\n>\n> - a\n> ```sh\n> run\n> ```\n> > [!tip] Inner\n> > x\n>\n> <!-- c -->\n')
    expect(callout).toMatchObject({ type: 'callout', calloutKind: 'warning', fold: '-', text: '**Careful** now' })
    expect(shape(callout!.children!)).toEqual(['paragraph', 'bulletList', 'code', ['callout', 'tip', ['paragraph']], 'fallback'])
    expect(callout!.children![0]!.inlines).toEqual([{ type: 'text', value: 'first line' }])
    expect(callout!.children![2]!.text).toBe('run')
  })

  it('keeps the marks of the first line after the header', () => {
    const [callout] = load('> [!note] T\n> **bold** and [[x]]\n> more\n')
    expect(blocksToMarkdown(callout!.children!)).toBe('**bold** and [[x]]\nmore')
  })

  it('an empty callout has no child; a quote of paragraphs stays a quote line', () => {
    expect(load('> [!note]\n')[0]).toMatchObject({ type: 'callout', calloutKind: 'note', children: [] })
    expect(shape(load('> a\n>\n> b\n'))).toEqual(['blockquote'])
    expect(shape(load('> a\n> > b\n'))).toEqual([['callout', null, ['paragraph', 'blockquote']]])
  })

  it('a raw child in a quote shows its text without the quote markers', () => {
    const [callout] = load('> [!info]\n> <div>\n> x\n>   </div>\n')
    expect(callout!.children![0]!.raw).toBe('<div>\nx\n  </div>')
  })

  it('writes a new callout with its header, a blank quote line before a first child that is not text', () => {
    const callout = setBlockPlainText(createEmptyBlock('callout'), 'Title\nBody')
    expect(blocksToMarkdown([callout])).toBe('> [!note] Title\n> Body')
    const list = { ...callout, fold: '-' as const, children: load('- a\n- b\n\nAfter\n') }
    expect(blocksToMarkdown([list])).toBe('> [!note]- Title\n>\n> - a\n> - b\n>\n> After')
    expect(blocksToMarkdown([{ ...callout, text: '', children: [] }])).toBe('> [!note]')
    expect(blocksToMarkdown([{ ...callout, calloutKind: undefined, children: [] }])).toBe('>')
    expect(blockPlainText(callout)).toBe('Title\nBody')
  })
})

describe('an edited callout rewrites only what changed', () => {
  const markdown = '# T\n\n> [!note] Title\n> first\n> line\n>\n> * a\n> * b\n>\n> ```sh\n> run\n> ```\n>\n>last\n\nAfter\n'

  it('one child: only its lines, after the quote marker', () => {
    expect(save(at(load(markdown), [1, 0], text('one\ntwo')))).toBe(markdown.replace('first\n> line', 'one\n> two'))
    // Children: the first line's paragraph, the list's two items, the code, the last line.
    expect(save(at(load(markdown), [1, 4], text('LAST')))).toBe(markdown.replace('>last', '>LAST'))
    expect(save(at(load(markdown), [1, 3], block => ({ ...block, text: 'run2' })))).toBe(markdown.replace('> run\n', '> run2\n'))
    // An edited list is written anew (as at the top level), in the quote.
    expect(save(at(load(markdown), [1, 2], text('b2')))).toBe(markdown.replace('> * a\n> * b', '> - a\n> - b2'))
  })

  it('the header: only its line', () => {
    const edit = (patch: Partial<BlockNode>) => save(at(load(markdown), [1], block => ({ ...block, ...patch })))
    expect(edit({ text: '**New** title' })).toBe(markdown.replace('[!note] Title', '[!note] **New** title'))
    expect(edit({ calloutKind: 'tip' })).toBe(markdown.replace('[!note]', '[!tip]'))
    expect(edit({ fold: '-' })).toBe(markdown.replace('[!note]', '[!note]-'))
  })

  it('adds, removes and moves children without touching the others', () => {
    const blocks = load(markdown)
    const children = blocks[1]!.children!
    const added = setBlockPlainText(createEmptyBlock('paragraph'), 'new')
    expect(save(at(blocks, [1], block => ({ ...block, children: [...children, added] })))).toBe(markdown.replace('>last', '>last\n>\n> new'))
    expect(save(at(blocks, [1, 4], () => null))).toBe(markdown.replace('\n>\n>last', ''))
    expect(save(at(blocks, [1, 3], () => null))).toBe(markdown.replace('```sh\n> run\n> ```\n>\n>last', 'last'))
    expect(save(at(blocks, [1], block => ({ ...block, children: [children[4]!, children[0]!] }))))
      .toBe('# T\n\n> [!note] Title\n> last\n>\n> first\n> line\n\nAfter\n')
  })

  it('a nested callout: its child\'s lines after both quote markers', () => {
    const nested = '> [!note] O\n> > [!tip] I\n> > inner\n> > second\n>\n> out\n'
    expect(save(at(load(nested), [0, 0, 0], text('X\nY')))).toBe('> [!note] O\n> > [!tip] I\n> > X\n> > Y\n>\n> out\n')
    expect(save(at(load(nested), [0, 0], block => ({ ...block, calloutKind: 'bug' })))).toBe(nested.replace('[!tip]', '[!bug]'))
    expect(save(at(load('>> [!tip] Deep\n>> x\n'), [0, 0, 0], text('y\nz')))).toBe('>> [!tip] Deep\n>> y\n> > z\n')
  })

  it('keeps lazy lines, CRLF and the end of the quote', () => {
    const lazy = '> [!note] T\n> a\nlazy\n>\n> b\n>\n'
    expect(save(at(load(lazy), [0, 1], text('B')))).toBe('> [!note] T\n> a\nlazy\n>\n> B\n>\n')
    const crlf = '> [!tip] T\r\n> body\r\n>\r\n> - a\r\n\r\nEnd\r\n'
    expect(save(at(load(crlf), [0, 0], text('x\ny')))).toBe('> [!tip] T\r\n> x\r\n> y\r\n>\r\n> - a\r\n\r\nEnd\r\n')
  })

  it('a plain quote with a list: its children like a callout\'s', () => {
    const quote = '> text\n>\n> - item\n'
    expect(shape(load(quote))).toEqual([['callout', null, ['paragraph', 'bulletList']]])
    expect(save(at(load(quote), [0, 0], text('new')))).toBe('> new\n>\n> - item\n')
    expect(save(at(load(quote), [0, 0], () => null))).toBe('> - item\n')
  })
})

describe('inserting a callout', () => {
  it('`> [!type] Title` then Enter: the callout, the caret in its first line', () => {
    const quote = lineToBlock('> [!warning]- Look', createEmptyBlock('paragraph'))
    const { blocks, focusIndex } = splitLine([quote], 0, '> [!warning]- Look', 18)
    expect(blocks[0]).toMatchObject({ id: quote.id, type: 'callout', calloutKind: 'warning', fold: '-', text: 'Look' })
    expect(shape(blocks)).toEqual([['callout', 'warning', ['paragraph']]])
    expect(focusIndex).toBe(0)
    expect(promoteBlockFromMarkdown(quote)[0]).toMatchObject({ type: 'callout', calloutKind: 'warning' })
  })

  it('slash command and Turn into: the text becomes the callout\'s first line', () => {
    const paragraph = setBlockPlainText(createEmptyBlock('paragraph'), 'Hello **you**')
    const callout = convertBlock(paragraph, 'callout')
    expect(blocksToMarkdown([callout])).toBe('> [!note]\n> Hello **you**')
    expect(convertBlock(callout, 'callout')).toBe(callout)
  })
})

describe('Turn into never drops a callout\'s content', () => {
  it('a callout of paragraphs keeps its Markdown: marks, links, wikilink targets', () => {
    const [callout] = load('> [!tip] **Bold** title\n> See [[target|alias]] and [x](https://x.y)\n>\n> `code` *em*\n')
    expect(canConvert(callout!)).toBe(true)
    expect(blocksToMarkdown([convertBlock(callout!, 'paragraph')]))
      .toBe('**Bold** title\nSee [[target|alias]] and [x](https://x.y)\n`code` *em*')
  })

  it('a callout or quote with a table, code or list cannot be turned into anything', () => {
    for (const markdown of ['> [!note]\n> | a |\n> | - |\n> | 1 |\n', '> [!note]\n> ```\n> x\n> ```\n', '> text\n>\n> - item\n']) {
      const [callout] = load(markdown)
      expect(canConvert(callout!)).toBe(false)
      for (const type of ['paragraph', 'heading', 'divider', 'callout'] as const)
        expect(convertBlock(callout!, type)).toBe(callout)
      expect(save([convertBlock(callout!, 'paragraph')])).toBe(markdown)
    }
  })
})

describe('quote padding and lists with a quote', () => {
  it('a `>` content line of indented code in a quote stays the code\'s', () => {
    const markdown = '> [!note]\n>\n>     code\n>     >\n'
    const blocks = load(markdown)
    expect(blocks[0]!.children!.map(child => [child.type, child.text])).toEqual([['code', 'code\n>']])
    expect(save(at(blocks, [0, 0], block => ({ ...block, text: 'code2\n>' })))).toBe('> [!note]\n>\n> ```\n> code2\n> >\n> ```\n')
  })

  it('a list with a quote or callout in an item stays whole and read-only, in place', () => {
    const markdown = 'Intro\n\n- a\n\n  > [!note] In list\n  > - x\n- b\n  1. c\n\n     > quoted\n\nOutro\n'
    const blocks = load(markdown)
    expect(shape(blocks)).toEqual(['paragraph', 'fallback', 'paragraph'])
    expect(blocks[1]!.raw).toBe(markdown.slice(7, markdown.indexOf('\n\nOutro')))
    expect(save(at(blocks, [0], text('Hello')))).toBe(markdown.replace('Intro', 'Hello'))
    // A list without a quote stays editable.
    expect(shape(load('- a\n  - b\n'))).toEqual(['bulletList', 'bulletList'])
  })
})
