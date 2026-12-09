import { readFileSync } from 'node:fs'

import { describe, expect, it } from 'vitest'

import { blocksToMarkdown } from './blocks-to-markdown'
import { parseMarkdownToDocument, serializeDocument } from './document'
import { attachmentLinkTarget, type EditorFiles, embedSize, fileSize, imageView, pastedFiles, pdfLayout, transferFiles, uploadIntoBlocks } from './files'
import type { BlockNode } from './types'

const load = (markdown: string) => parseMarkdownToDocument(markdown).blocks
const save = (blocks: BlockNode[]) => serializeDocument({ blocks })

describe('image lines (ADR-026 § 2)', () => {
  it('reads `![[target]]` and `![[target|alt]]` alone on a line as image blocks', () => {
    const blocks = load('![[a.png|alt]]\n\n![[sub/My photo.png]]\n\nSee ![[a.png]] inline.\n\n> ![[q.png]]\n')
    expect(blocks.map(b => [b.type, b.embed, b.url, b.alt])).toEqual([
      ['image', true, 'a.png', 'alt'],
      ['image', true, 'sub/My photo.png', ''],
      ['paragraph', undefined, undefined, undefined],
      ['blockquote', undefined, undefined, undefined],
    ])
  })

  it('round-trips embeds and relative images byte for byte, also when written anew', () => {
    const markdown = '# Trip\n\n![[a.png|alt]]\n\n![](../attachments/b.png)\n\n![[c.png]]\n'
    const blocks = load(markdown)
    expect(save(blocks)).toBe(markdown)
    // Each image block's own Markdown is its source line (an edit elsewhere keeps them).
    expect(blocks.slice(1).map(b => blocksToMarkdown([{ ...b, source: undefined }]))).toEqual(['![[a.png|alt]]', '![](../attachments/b.png)', '![[c.png]]'])
    const edited = blocks.map(b => b.type === 'heading' ? { ...b, inlines: [{ type: 'text' as const, value: 'Trip 2' }] } : b)
    expect(save(edited)).toBe(markdown.replace('Trip', 'Trip 2'))
  })

  it('keeps a note transclusion `![[Note]]` as text with its wikilink, and embeds files by extension', () => {
    const markdown = '![[Meeting notes]]\n\n![[Note#Heading]]\n\n![[doc.PDF]]\n\n![[scan.jpeg#page]]\n'
    const blocks = load(markdown)
    expect(blocks.map(b => [b.type, b.url ?? null])).toEqual([
      ['paragraph', null],
      ['paragraph', null],
      ['image', 'doc.PDF'],
      ['image', 'scan.jpeg#page'],
    ])
    expect(blocks[0]!.inlines!.some(inline => inline.type === 'wikilink' && inline.target === 'Meeting notes')).toBe(true)
    expect(save(blocks)).toBe(markdown)
  })

  it('reads `|300` and `|300x200` as Obsidian\'s size, not as alt, and writes them back', () => {
    const markdown = '![[a.png|300]]\n\n![[b.png|300x200]]\n\n![[c.png|A cat|120]]\n\n![[d.png|2024]]\n'
    const blocks = load(markdown)
    expect(blocks.map(b => [b.alt, b.size])).toEqual([['', '300'], ['', '300x200'], ['A cat', '120'], ['', '2024']])
    expect(blocks.map(b => embedSize(b.size))).toEqual([{ width: 300 }, { width: 300, height: 200 }, { width: 120 }, { width: 2024 }])
    expect(blocks.map(b => blocksToMarkdown([{ ...b, source: undefined }]))).toEqual(markdown.trim().split('\n\n'))
    expect(embedSize(undefined)).toEqual({})
    expect(embedSize('wide')).toEqual({})
  })

  it('never writes broken `![[…]]` syntax: a target with brackets or `|` becomes a Markdown image', () => {
    const embed: BlockNode = { id: 'e', type: 'image', embed: true, url: 'a]]b.png', alt: '' }
    expect(blocksToMarkdown([embed])).toBe('![](a]]b.png)')
    expect(blocksToMarkdown([{ ...embed, url: 'a|b.png', alt: 'x' }])).toBe('![x](a|b.png)')
    expect(blocksToMarkdown([{ ...embed, url: 'a.png', alt: 'x]]' }])).toBe('![x\\]\\]](a.png)')
    expect(blocksToMarkdown([{ ...embed, url: 'a.png', alt: 'ok' }])).toBe('![[a.png|ok]]')
  })

  it('writes an upload placeholder as nothing, and the image once it is uploaded', () => {
    const placeholder: BlockNode = { id: 'u', type: 'image', url: '', alt: '', uploading: 'photo.png' }
    expect(save([...load('Intro\n'), placeholder])).toBe('Intro\n')
    expect(save([...load('Intro\n'), { ...placeholder, uploading: undefined, url: '../attachments/photo.png' }]))
      .toBe('Intro\n\n![](../attachments/photo.png)\n')
  })
})

describe('imageView', () => {
  const files: EditorFiles = {
    accept: 'image/*',
    resolve: target => target === 'logo.svg' || target === 'attachments/logo.svg'
      ? { src: '/api/attachments/attachments/logo.svg?vault=v', path: 'attachments/logo.svg' }
      : { broken: 'missing' },
  }

  it('binds http(s) as is and sends relative paths and embeds through the host', () => {
    expect(imageView('https://example.com/a.png', false, files)).toEqual({ src: 'https://example.com/a.png' })
    expect(imageView('attachments/logo.svg', false, files)).toEqual({ src: '/api/attachments/attachments/logo.svg?vault=v', path: 'attachments/logo.svg' })
    expect(imageView('logo.svg', true, files)).toMatchObject({ path: 'attachments/logo.svg' })
    expect(imageView('nope.png', true, files)).toEqual({ broken: 'missing' })
    expect(imageView('  ', false, files)).toBeNull()
  })

  it('never binds a refused URL', () => {
    for (const url of ['javascript:alert(1)', 'data:image/svg+xml,<svg/>', 'file:///x.png', 'mailto:a@b.c', '//evil.example/x.png'])
      expect(imageView(url, false, files), url).toEqual({ broken: 'unsafe' })
  })

  it('shows an SVG through <img> only (no v-html, <object>, <embed>, <iframe> or inline <svg>)', () => {
    const source = readFileSync(new URL('./components/blocks/ImageBlock.vue', import.meta.url), 'utf8')
    expect(source).toMatch(/<img\s[^>]*:src="src"/)
    for (const banned of ['v-html', 'innerHTML', '<object', '<embed', '<iframe', '<svg'])
      expect(source, banned).not.toContain(banned)
  })
})

describe('PDFs and links to files (card A3)', () => {
  it('shows a PDF in a frame, else a card below 768px or with no inline viewer', () => {
    expect(pdfLayout(false, true)).toBe('frame')
    expect(pdfLayout(false, undefined)).toBe('frame')
    expect(pdfLayout(false, false)).toBe('card')
    expect(pdfLayout(true, true)).toBe('card')
  })

  it('frames only the host\'s PDF URL, never sandboxed, and opens it with noopener noreferrer', () => {
    const source = readFileSync(new URL('./components/blocks/PdfEmbed.vue', import.meta.url), 'utf8')
    expect(source.match(/<iframe[^>]*>/g)).toEqual(['<iframe :src="file.pdf" :title="name" class="pdf-view" />'])
    expect(source).not.toContain('sandbox=')
    for (const link of source.match(/<a [^>]*>/g)!)
      expect(link).toContain('target="_blank" rel="noopener noreferrer"')
  })

  it('takes a Markdown link\'s relative path or a wikilink to an allowed type only', () => {
    expect(attachmentLinkTarget('../attachments/spec.pdf', true)).toBe('../attachments/spec.pdf')
    expect(attachmentLinkTarget('scan.PNG?x=1#y', true)).toBe('scan.PNG?x=1#y')
    for (const url of ['https://example.com/a.pdf', 'javascript:alert(1)//a.pdf', 'data:application/pdf,x.pdf', '//evil.example/a.pdf', 'notes.md', 'x.html', 'mailto:a@b.pdf'])
      expect(attachmentLinkTarget(url, true), url).toBeNull()
    expect(attachmentLinkTarget('spec.pdf', false)).toBe('spec.pdf')
    expect(attachmentLinkTarget('notes.md.pdf', false)).toBe('notes.md.pdf')
    for (const target of ['x.html', 'Plan', 'notes.md'])
      expect(attachmentLinkTarget(target, false), target).toBeNull()
  })

  it('writes a file size in decimal units', () => {
    expect([999, 1536, 2_400_000].map(n => fileSize(n, 'en-US'))).toEqual(['999B', '1.5 kB', '2.4 MB'])
  })
})

describe('transferFiles', () => {
  const file = new File(['x'], 'image.png', { type: 'image/png' })

  it('takes the files of a paste or drop that carries some', () => {
    expect(transferFiles({ types: ['Files'], files: [file] as unknown as FileList })).toEqual([file])
    // While dragging over, the list is hidden but the type is known.
    expect(transferFiles({ types: ['Files'], files: [] as unknown as FileList })).toEqual([])
  })

  it('pastes text, not the picture of it, when the clipboard carries both (spreadsheet cells)', () => {
    const data = (text: string) => ({ types: ['Files', 'text/plain'], files: [file] as unknown as FileList, getData: () => text })
    expect(pastedFiles(data('A1\tB1'))).toEqual([])
    expect(pastedFiles(data(''))).toEqual([file])
    expect(pastedFiles({ types: ['text/plain'], files: [] as unknown as FileList, getData: () => 'x' })).toEqual([])
    expect(pastedFiles(null)).toEqual([])
  })

  it('leaves text pastes and block drags alone', () => {
    expect(transferFiles({ types: ['text/plain', 'text/html'], files: [] as unknown as FileList })).toBeNull()
    expect(transferFiles({ types: ['application/x-fluffmind-block-id', 'text/plain'], files: [] as unknown as FileList })).toBeNull()
    expect(transferFiles(null)).toBeNull()
  })
})

describe('uploadIntoBlocks', () => {
  const line = (id: string): BlockNode => ({ id, type: 'paragraph', inlines: [{ type: 'text', value: id }] })
  const named = (...names: string[]) => names.map(name => new File(['x'], name))
  const view = (blocks: BlockNode[]) => blocks.map(b => b.type === 'image' ? (b.uploading ? `…${b.uploading}` : b.url ?? '') : b.id)

  function editor(initial: BlockNode[]) {
    let blocks = initial
    let n = 0
    const states: string[][] = []
    return {
      io: { get: () => blocks, set: (next: BlockNode[]) => { blocks = next; states.push(view(next)) } },
      newId: () => `u${++n}`,
      states,
      blocks: () => blocks,
      remove: (id: string) => { blocks = blocks.filter(b => b.id !== id) },
    }
  }

  it('puts one placeholder per file after the block at once, then each image in order', async () => {
    const e = editor([line('a'), line('b')])
    await uploadIntoBlocks(e.io, 'a', named('1.png', '2.png', '3.png'), async file => `../attachments/${file.name}`, e.newId)
    expect(e.states[0]).toEqual(['a', '…1.png', '…2.png', '…3.png', 'b'])
    expect(view(e.blocks())).toEqual(['a', '../attachments/1.png', '../attachments/2.png', '../attachments/3.png', 'b'])
    expect(e.blocks().every(b => !('uploading' in b))).toBe(true)
  })

  it('uploads one file at a time, in order', async () => {
    const e = editor([line('a')])
    const order: string[] = []
    let running = 0
    await uploadIntoBlocks(e.io, 'a', named('1.png', '2.png'), async (file) => {
      expect(running++).toBe(0)
      order.push(file.name)
      await Promise.resolve()
      running--
      return file.name
    }, e.newId)
    expect(order).toEqual(['1.png', '2.png'])
  })

  it('removes the placeholder of a failed upload and keeps the others', async () => {
    const e = editor([line('a')])
    await uploadIntoBlocks(e.io, 'a', named('ok.png', 'bad.docx', 'ok2.png'), async file => file.name.endsWith('.docx') ? null : file.name, e.newId)
    expect(view(e.blocks())).toEqual(['a', 'ok.png', 'ok2.png'])
  })

  it('appends at the end when the block is unknown, and skips a placeholder deleted meanwhile', async () => {
    const e = editor([line('a')])
    await uploadIntoBlocks(e.io, 'gone', named('1.png', '2.png'), async (file) => {
      if (file.name === '1.png') e.remove('u2')
      return file.name
    }, e.newId)
    expect(view(e.blocks())).toEqual(['a', '1.png'])
  })
})
