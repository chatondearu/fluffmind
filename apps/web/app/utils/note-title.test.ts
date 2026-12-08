import { createEmptyBlock } from '@fluffmind/editor-blocks/src/block-text'
import { parseMarkdownToDocument, serializeDocument } from '@fluffmind/editor-blocks/src/document'
import { describe, expect, it } from 'vitest'

import cases from './fixtures/note-titles.json'
import { parseNoteSourceFile } from './note-source'
import { blocksWithTitle, frontmatterTitle, noteDisplayTitle, opensWithH1, splitTitleFromBlocks } from './note-title'

describe('noteDisplayTitle', () => {
  // The binary's `parser.rs` runs the same table.
  it.each(cases)('$case', ({ file, title }) => {
    // The binary drops a BOM before the frontmatter, as gray-matter does.
    const { frontmatter, content } = parseNoteSourceFile(file.replace(/^\uFEFF/, ''))
    expect(noteDisplayTitle({ id: 'folder/name', frontmatter, content })).toBe(title)
  })

  it('reads a scalar title only', () => {
    expect(frontmatterTitle({ title: ['a'] })).toBeNull()
    expect(frontmatterTitle({ title: 0 })).toBe('0')
    expect(opensWithH1('\uFEFF# Heading')).toBe(true)
  })
})

describe('page title', () => {
  const split = (markdown: string) => splitTitleFromBlocks(parseMarkdownToDocument(markdown).blocks, markdown)

  it('takes a first-line `# ` heading out of the body, nothing else', () => {
    expect(split('# Title\n\nBody').title).toBe('Title')
    expect(split('# Title\n\nBody').bodyBlocks).toHaveLength(1)
    for (const markdown of ['Title\n=====\n\nBody', 'Intro\n\n# Later', '## Section'])
      expect(split(markdown)).toMatchObject({ title: '', bodyBlocks: parseMarkdownToDocument(markdown).blocks.map(() => expect.anything()) })
  })

  it('writes a heading only for a title', () => {
    const body = [createEmptyBlock('paragraph')]
    expect(blocksWithTitle('  ', body)).toBe(body)
    expect(serializeDocument({ blocks: blocksWithTitle(' Hello ', split('Body').bodyBlocks) })).toBe('# Hello\n\nBody')
  })
})
