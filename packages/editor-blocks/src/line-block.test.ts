import { describe, expect, it } from 'vitest'

import { blockPlainText, createEmptyBlock } from './block-text'
import { blocksToMarkdown } from './blocks-to-markdown'
import { parseMarkdownToDocument } from './document'
import { blockKind, blockToLine, convertBlock, insertLink, lineToBlock, splitLine, toggleWrap } from './line-block'
import { filterSlashCommands } from './slash-commands'
import type { BlockNode } from './types'

const blocks = (md: string) => parseMarkdownToDocument(md).blocks
const text = (line: string) => lineToBlock(line, createEmptyBlock('paragraph'))

describe('live preview lines', () => {
  it('shows each line block as its whole Markdown line', () => {
    const doc = blocks('## First week\n\n- [ ] Read **it**\n- [x] Done\n\n1. One\n2. Two\n\n> Tip: [[roadmap]]\n\n- bullet')
    expect(doc.map((b, i) => blockToLine(b, i === 4 ? 2 : 1))).toEqual([
      '## First week', '- [ ] Read **it**', '- [x] Done', '1. One', '2. Two', '> Tip: [[roadmap]]', '- bullet',
    ])
    expect(doc.map(blockKind)).toEqual(['h2', 'task', 'task', 'ol', 'ol', 'quote', 'ul'])
  })

  it('lets the prefix set the type, keeping the id', () => {
    const heading = blocks('## First week')[0]!
    const plain = lineToBlock('First week', heading)
    expect(plain.id).toBe(heading.id)
    expect(plain.type).toBe('paragraph')
    expect(blockKind(text('### x'))).toBe('h3')
    expect(blockKind(text('> x'))).toBe('quote')
    expect(blockKind(text('1. x'))).toBe('ol')
    expect(blockKind(text('* x'))).toBe('ul')
    const task = text('- [x] Ship')
    expect([task.type, task.checked, blockPlainText(task)]).toEqual(['taskList', true, 'Ship'])
    // Not a prefix: `#tag`, `-x`, a divider before blur (the blur promotes it).
    expect(blockKind(text('#tag'))).toBe('p')
    expect(blockKind(text('-x'))).toBe('p')
    expect(blockKind(text('---'))).toBe('p')
  })

  it('parses the line\'s inline Markdown', () => {
    const block = text('**bold** and *slanted* [[roadmap]]')
    expect(block.inlines?.map(i => i.type)).toEqual(['strong', 'text', 'emphasis', 'text', 'wikilink'])
    expect(blockToLine(block)).toBe('**bold** and *slanted* [[roadmap]]')
  })

  it('round-trips a note through its lines', () => {
    const md = '## Now\n\n- [x] Rust core front door\n- [ ] UI redesign\n\nSee [[guides/onboarding]].'
    const doc = blocks(md)
    const again = doc.map(b => lineToBlock(blockToLine(b), b))
    expect(blocksToMarkdown(again)).toBe(md)
  })
})

describe('splitLine (Enter)', () => {
  const ids = (list: BlockNode[]) => list.map(blockKind)

  it('continues a list with an empty item of its type, the caret after its prefix', () => {
    const doc = blocks('- [x] Ship one small fix\n\n## Tools')
    const line = blockToLine(doc[0]!)
    const m = splitLine(doc, 0, line, line.length)
    expect(ids(m.blocks)).toEqual(['task', 'task', 'h2'])
    expect(m.blocks[1]!.checked).toBe(false)
    expect([m.focusIndex, m.focusOffset]).toEqual([1, '- [ ] '.length])
  })

  it('turns an empty list item into text', () => {
    const doc = blocks('- [ ] a')
    const empty = createEmptyBlock('taskList')
    const m = splitLine([...doc, empty], 1, '- [ ] ', 6)
    expect(ids(m.blocks)).toEqual(['task', 'p'])
    expect(m.blocks[1]!.id).toBe(empty.id)
  })

  it('splits text at the caret; the rest goes to a new text block', () => {
    const doc = blocks('## First week')
    const m = splitLine(doc, 0, '## First week', 8)
    expect(m.blocks.map(b => blockToLine(b))).toEqual(['## First', ' week'])
    expect(ids(m.blocks)).toEqual(['h2', 'p'])
    // At the very start: an empty line above, the heading keeps its type.
    expect(ids(splitLine(doc, 0, '## First week', 0).blocks)).toEqual(['p', 'h2'])
  })
})

describe('menus and keys', () => {
  it('turns a block into another type with the same text', () => {
    const p = blocks('Welcome to the team')[0]!
    const quote = convertBlock(p, 'blockquote')
    expect([quote.id, blockToLine(quote)]).toEqual([p.id, '> Welcome to the team'])
    expect(blockToLine(convertBlock(quote, 'taskList'))).toBe('- [ ] Welcome to the team')
    expect(convertBlock(p, 'divider')).toEqual({ id: p.id, type: 'divider' })
  })

  it('wraps and unwraps a selection', () => {
    expect(toggleWrap('a bold b', 2, 6, '**')).toEqual({ line: 'a **bold** b', from: 4, to: 8 })
    expect(toggleWrap('a **bold** b', 4, 8, '**')).toEqual({ line: 'a bold b', from: 2, to: 6 })
  })

  it('replaces the typed [[ with the picked link', () => {
    expect(insertLink('See [[ now', 4, '[[roadmap]]')).toEqual({ line: 'See [[roadmap]] now', caret: 15 })
    expect(insertLink('See [[', 4, '[Invoice #12.pdf](a/Invoice%20%2312.pdf)')).toEqual({ line: 'See [Invoice #12.pdf](a/Invoice%20%2312.pdf)', caret: 44 })
  })

  it('lists the prototype\'s slash menu, filters it, and finds the other blocks by name', () => {
    const label = (key: string) => ({ text: 'Text', heading1: 'Heading 1', heading2: 'Heading 2', heading3: 'Heading 3', todo: 'To-do', link: 'Link to note', code: 'Code block' } as Record<string, string>)[key] ?? key
    expect(filterSlashCommands('', label).map(c => c.key)).toEqual(['text', 'heading1', 'heading2', 'heading3', 'bulleted', 'numbered', 'todo', 'quote', 'divider', 'link', 'date'])
    expect(filterSlashCommands('head', label).map(c => c.key)).toEqual(['heading1', 'heading2', 'heading3'])
    expect(filterSlashCommands('link', label).map(c => c.key)).toEqual(['link'])
    expect(filterSlashCommands('code', label).map(c => c.key)).toEqual(['code'])
    // "Turn into": block types only, no link, date or extra blocks.
    expect(filterSlashCommands('', label, 'block').map(c => c.key)).toEqual(['text', 'heading1', 'heading2', 'heading3', 'bulleted', 'numbered', 'todo', 'quote', 'divider'])
  })

  it('offers /image and /media to an editor that can upload, /embed to one that picks vault files', () => {
    const label = (key: string) => ({ image: 'Image', media: 'Image or file', embed: 'Embed a file' } as Record<string, string>)[key] ?? key
    const local = { upload: true, embed: true }
    const remote = { embed: true }
    // A writer on a local vault: both uploads and /embed; on a remote vault: /embed only.
    expect(filterSlashCommands('ima', label, 'slash', local).map(c => c.key)).toEqual(['image', 'media', 'embed'])
    expect(filterSlashCommands('upload', label, 'slash', local).map(c => c.key)).toEqual(['image', 'media'])
    // Typed by its command name, whatever its label says.
    expect(filterSlashCommands('media', label, 'slash', local).map(c => c.key)).toEqual(['media'])
    expect(filterSlashCommands('embed', label, 'slash', local).map(c => c.key)).toEqual(['embed'])
    expect(filterSlashCommands('ima', label, 'slash', remote).map(c => c.key)).toEqual(['embed'])
    expect(filterSlashCommands('emb', label, 'slash', remote).map(c => c.key)).toEqual(['embed'])
    // No files host: none of them; the empty URL image block is no longer offered.
    expect(filterSlashCommands('ima', label).map(c => c.key)).toEqual([])
    expect(filterSlashCommands('emb', label).map(c => c.key)).toEqual([])
    expect(filterSlashCommands('', label, 'slash', local).map(c => c.key)).not.toContain('media')
    expect(filterSlashCommands('', label, 'slash', local).map(c => c.key)).not.toContain('embed')
    // "Turn into" never lists them.
    expect(filterSlashCommands('ima', label, 'block', local)).toEqual([])
    expect(filterSlashCommands('emb', label, 'block', local)).toEqual([])
    expect(filterSlashCommands('image', label, 'slash', local).find(c => c.key === 'image')?.images).toBe(true)
  })

  it('offers /template to a writer whose host picks templates, never to a reader or in "Turn into"', () => {
    const label = (key: string) => ({ template: 'Template', code: 'Code block' } as Record<string, string>)[key] ?? key
    const writer = { template: true }
    expect(filterSlashCommands('templ', label, 'slash', writer).map(c => c.key)).toEqual(['template'])
    expect(filterSlashCommands('insert', label, 'slash', writer).map(c => c.key)).toEqual(['template'])
    expect(filterSlashCommands('snippet', label, 'slash', writer).map(c => c.key)).toEqual(['code', 'template'])
    // A reader (or a host without templates): no /template.
    expect(filterSlashCommands('templ', label).map(c => c.key)).toEqual([])
    expect(filterSlashCommands('', label, 'slash', writer).map(c => c.key)).not.toContain('template')
    expect(filterSlashCommands('templ', label, 'block', writer)).toEqual([])
  })
})
