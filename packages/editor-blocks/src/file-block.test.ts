import { describe, expect, it } from 'vitest'

import { setBlockPlainText } from './block-text'
import { blocksToMarkdown } from './blocks-to-markdown'
import { parseMarkdownToDocument, serializeDocument } from './document'
import { type EditorFiles, fileLinkBlock, fileView, uploadIntoBlocks } from './files'
import { canConvert } from './line-block'
import { promoteBlockFromMarkdown } from './block-markdown'
import type { BlockNode } from './types'

const load = (markdown: string) => parseMarkdownToDocument(markdown).blocks
const save = (blocks: BlockNode[]) => serializeDocument({ blocks })

describe('attachment chips (ADR-029 § 6)', () => {
  it('reads the four link forms alone on a line as file blocks', () => {
    const blocks = load('[[spec.pdf]]\n\n[[files/spec.pdf|The spec]]\n\n[spec](../files/spec.pdf)\n\n[My *quote*](<attachments/Quote 2.pdf> "t")\n')
    expect(blocks.map(b => [b.type, b.embed ?? false, b.url, b.alt])).toEqual([
      ['file', true, 'spec.pdf', ''],
      ['file', true, 'files/spec.pdf', 'The spec'],
      ['file', false, '../files/spec.pdf', 'spec'],
      ['file', false, 'attachments/Quote 2.pdf', 'My quote'],
    ])
  })

  it('writes each one back byte for byte, also when written anew', () => {
    const lines = ['[[spec.pdf]]', '[[files/spec.pdf|The spec]]', '[spec](../files/spec.pdf)', '[My *quote*](<attachments/Quote 2.pdf> "t")', '[\\[draft\\]](a.PNG)', '[[a_b_.pdf|The *spec*]]']
    const markdown = `# Files\r\n\r\n${lines.join('\r\n\r\n')}\r\n`
    const blocks = load(markdown)
    expect(save(blocks)).toBe(markdown)
    expect(blocks.slice(1).map(b => blocksToMarkdown([{ ...b, source: undefined }]))).toEqual(lines)
    const edited = blocks.map(b => b.type === 'heading' ? { ...b, inlines: [{ type: 'text' as const, value: 'Docs' }] } : b)
    expect(save(edited)).toBe(markdown.replace('Files', 'Docs'))
  })

  it('leaves links inside a sentence, note links and web links as they were', () => {
    const blocks = load('See [[spec.pdf]] here.\n\nRead [spec](../files/spec.pdf).\n\n[[Meeting notes]]\n\n[web](https://example.com/a.pdf)\n\n[a](x.pdf) [b](y.pdf)\n\n[![cover](a.png)](doc.pdf)\n')
    expect(blocks.map(b => b.type)).toEqual(['paragraph', 'paragraph', 'paragraph', 'paragraph', 'paragraph', 'paragraph'])
  })

  it('reads a chip in a callout, keeps one in a list item or quote line inline', () => {
    const markdown = '> [!note] Files\n> [[a.pdf]]\n>\n> [b](b.pdf)\n\n> [!tip] More\n> [c](c.pdf)\n'
    const [callout, tip] = load(markdown)
    expect(callout!.children?.map(b => [b.type, b.raw])).toEqual([['file', '[[a.pdf]]'], ['file', '[b](b.pdf)']])
    expect(tip!.children?.map(b => [b.type, b.raw])).toEqual([['file', '[c](c.pdf)']])
    expect(save(load(markdown))).toBe(markdown)
    expect(load('- [[a.pdf]]\n\n> [[b.pdf]]\n').map(b => b.type)).toEqual(['bulletList', 'blockquote'])
  })

  it('is never edited, turned into a text block or promoted from Rendered mode', () => {
    const chip = load('[# 1](a.pdf)\n')[0]!
    expect(setBlockPlainText(chip, 'x')).toBe(chip)
    expect(canConvert(chip)).toBe(false)
    expect(promoteBlockFromMarkdown(chip)).toEqual([chip])
  })
})

describe('fileLinkBlock', () => {
  it('writes `[name](url)`, escaping the name and wrapping a URL with spaces or parentheses', () => {
    expect(fileLinkBlock('i', 'Quote.pdf', 'attachments/Quote.pdf').raw).toBe('[Quote.pdf](attachments/Quote.pdf)')
    expect(fileLinkBlock('i', 'a [b].pdf', 'attachments/a [b].pdf').raw).toBe('[a \\[b\\].pdf](<attachments/a [b].pdf>)')
    expect(fileLinkBlock('i', 'c(1).pdf', 'attachments/c(1).pdf').raw).toBe('[c(1).pdf](<attachments/c(1).pdf>)')
    // It reads back as the same chip.
    const read = load(`${fileLinkBlock('i', 'a [b].pdf', 'attachments/a [b].pdf').raw}\n`)[0]!
    expect([read.type, read.alt]).toEqual(['file', 'a [b].pdf'])
  })
})

describe('fileView', () => {
  const files: EditorFiles = { accept: '', resolve: (target, embed) => ({ pdf: `/f/${target}`, path: `${embed}:${target}`, size: 3 }) }

  it('resolves a wikilink by Obsidian\'s rules and a Markdown path relative to the note', () => {
    expect(fileView('spec.pdf', true, files)).toEqual({ pdf: '/f/spec.pdf', path: 'true:spec.pdf', size: 3 })
    expect(fileView('../a.pdf', false, files)).toEqual({ pdf: '/f/../a.pdf', path: 'false:../a.pdf', size: 3 })
  })

  it('refuses a scheme, says missing for an empty target, waits without a host', () => {
    expect(fileView('javascript:alert(1)//a.pdf', false, files)).toEqual({ broken: 'unsafe' })
    expect(fileView(' ', false, files)).toEqual({ broken: 'missing' })
    expect(fileView('a.pdf', false)).toBeNull()
  })
})

describe('uploadIntoBlocks: images and other files', () => {
  it('makes an image line for an image and a chip for a PDF, named by the stored file', async () => {
    let blocks: BlockNode[] = [{ id: 'a', type: 'paragraph', inlines: [{ type: 'text', value: 'a' }] }]
    let n = 0
    const stored: Record<string, string> = { 'photo.png': 'attachments/photo.png', 'Quote.pdf': 'attachments/Quote-1.pdf' }
    await uploadIntoBlocks({ get: () => blocks, set: (next) => { blocks = next } }, 'a', [new File(['x'], 'photo.png'), new File(['x'], 'Quote.pdf')], async file => stored[file.name]!, () => `u${++n}`)
    expect(blocks.map(b => [b.id, b.type, b.url])).toEqual([['a', 'paragraph', undefined], ['u1', 'image', 'attachments/photo.png'], ['u2', 'file', 'attachments/Quote-1.pdf']])
    expect(save(blocks)).toBe('a\n\n![](attachments/photo.png)\n\n[Quote-1.pdf](attachments/Quote-1.pdf)')
  })
})
