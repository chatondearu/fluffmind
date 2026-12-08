import { blockPlainText } from '@fluffmind/editor-blocks/src/block-text'
import { parseMarkdownToDocument } from '@fluffmind/editor-blocks/src/document'
import { LOSSLESS_CORPUS } from '@fluffmind/editor-blocks/src/fixtures/lossless-corpus'
import { describe, expect, it } from 'vitest'

import cases from './fixtures/note-titles.json'
import { parseNoteSourceFile } from './note-source'
import {
  documentMarkdown,
  frontmatterTitle,
  headingToBody,
  noteDisplayTitle,
  pageTitle,
  takeTitleHeading,
  titleInFrontmatter,
} from './note-title'

describe('noteDisplayTitle', () => {
  // The binary's `parser.rs` runs the same table; this is the app's path (source split,
  // the title as written, then the rule the page title's placeholder uses).
  it.each(cases)('$case', ({ file, title }) => {
    const { frontmatter, content, titleText } = parseNoteSourceFile(file)
    expect(noteDisplayTitle({ id: 'folder/name', frontmatterTitle: frontmatterTitle(frontmatter, titleText), content })).toBe(title)
  })
})

describe('page title', () => {
  const load = (markdown: string) => takeTitleHeading(parseMarkdownToDocument(markdown).blocks, markdown)

  it.each([
    '# [[Other note]]',
    '# ~~strike~~ x',
    '# [link](x.md)',
    '# A <b>x</b> <!-- note -->',
    '# Heading ##',
  ])('writes %s back as is until it is edited', (line) => {
    const { heading, bodyBlocks } = load(`${line}\n\nBody [[a]]`)
    expect(heading?.source).toBe(line)
    expect(documentMarkdown(heading, heading!.text, bodyBlocks)).toBe(`${line}\n\nBody [[a]]`)
    expect(documentMarkdown(heading, 'New title', bodyBlocks)).toBe('# New title\n\nBody [[a]]')
    expect(documentMarkdown(heading, '  ', bodyBlocks)).toBe('Body [[a]]')
  })

  it.each([...LOSSLESS_CORPUS, ['title then a raw block', '\n# Title\n<!-- c -->\n\n[r]: https://x\n']])(
    'the note page writes back %s as it was read',
    (_label, markdown) => {
      const { heading, bodyBlocks } = load(markdown)
      expect(documentMarkdown(heading, heading?.text ?? '', bodyBlocks)).toBe(markdown)
    },
  )

  it('shows the heading as the tree does', () => {
    expect(load('# *Big* [[plan]]').heading?.text).toBe('Big [[plan]]')
    expect(load('# Only').bodyBlocks).toEqual([])
  })

  it('leaves the body alone without a first-line `# ` heading', () => {
    for (const markdown of ['Title\n=====\n\nBody', 'Intro\n\n# Later', '## Section']) {
      const blocks = parseMarkdownToDocument(markdown).blocks
      expect(takeTitleHeading(blocks, markdown)).toEqual({ heading: null, bodyBlocks: blocks })
    }
  })

  it('puts the heading back in the body when a `title` names the note', () => {
    const { heading, bodyBlocks } = load('# [[Other note]]\n\nBody')
    const back = headingToBody(heading, heading!.text, bodyBlocks)
    expect(back[0]).toBe(heading!.block)
    expect(blockPlainText(headingToBody(heading, 'Edited', bodyBlocks)[0]!)).toBe('Edited')
    expect(headingToBody(heading, '', bodyBlocks)).toBe(bodyBlocks)
    expect(headingToBody(null, '', bodyBlocks)).toBe(bodyBlocks)
  })

  it('shows a loaded `title` as written, a typed one as typed, else the heading', () => {
    const fm = { title: '2024-01-02T00:00:00.000Z' }
    expect(pageTitle(fm, { value: fm.title, text: '2024-01-02' }, '')).toBe('2024-01-02')
    expect(pageTitle({ title: 1000 }, { value: 1000, text: '1e3' }, '')).toBe('1e3')
    expect(pageTitle({ title: 'Typed' }, { value: fm.title, text: '2024-01-02' }, '')).toBe('Typed')
    expect(pageTitle({ title: '' }, { value: '', text: null }, 'H')).toBe('')
    for (const title of [null, ['a'], { x: 1 }])
      expect(pageTitle({ title }, { value: title, text: null }, 'Heading')).toBe('Heading')
    expect(titleInFrontmatter({ title: 0 })).toBe(true)
    expect(titleInFrontmatter({ title: null })).toBe(false)
  })
})
