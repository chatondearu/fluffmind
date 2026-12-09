import { readFileSync } from 'node:fs'

import { describe, expect, it } from 'vitest'

import { blocksToMarkdown } from './blocks-to-markdown'
import { parseMarkdownToDocument, serializeDocument } from './document'
import { type EditorFiles, imageView, transferFiles } from './files'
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

describe('transferFiles', () => {
  const file = new File(['x'], 'image.png', { type: 'image/png' })

  it('takes the files of a paste or drop that carries some', () => {
    expect(transferFiles({ types: ['Files'], files: [file] as unknown as FileList })).toEqual([file])
    // While dragging over, the list is hidden but the type is known.
    expect(transferFiles({ types: ['Files'], files: [] as unknown as FileList })).toEqual([])
  })

  it('leaves text pastes and block drags alone', () => {
    expect(transferFiles({ types: ['text/plain', 'text/html'], files: [] as unknown as FileList })).toBeNull()
    expect(transferFiles({ types: ['application/x-fluffmind-block-id', 'text/plain'], files: [] as unknown as FileList })).toBeNull()
    expect(transferFiles(null)).toBeNull()
  })
})
