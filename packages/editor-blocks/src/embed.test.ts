import { describe, expect, it } from 'vitest'

import { blocksToMarkdown } from './blocks-to-markdown'
import { parseMarkdownToDocument } from './document'
import { editFileBlock, fileMenuItems, toggleEmbed, toggleFileBlock } from './embed'

const one = (markdown: string) => parseMarkdownToDocument(markdown).blocks[0]!

describe('toggleEmbed', () => {
  it('adds or removes the leading ! of the four forms, nothing else', () => {
    const pairs: [string, string][] = [
      ['[The spec](../files/spec.pdf)', '![The spec](../files/spec.pdf)'],
      ['[[spec.pdf]]', '![[spec.pdf]]'],
      ['[[files/spec.pdf|The spec]]', '![[files/spec.pdf|The spec]]'],
      ['[a \\[b\\]](<attachments/Quote 2.pdf> "Title")', '![a \\[b\\]](<attachments/Quote 2.pdf> "Title")'],
    ]
    for (const [link, embed] of pairs) {
      expect(toggleEmbed(link)).toBe(embed)
      expect(toggleEmbed(embed)).toBe(link)
    }
  })

  it('fills an empty link text with the file name, only when turning into a link', () => {
    expect(toggleEmbed('![](attachments/diagram.png)')).toBe('[diagram.png](attachments/diagram.png)')
    expect(toggleEmbed('![](<a/Quote%202 [x].pdf>)')).toBe('[Quote 2 \\[x\\].pdf](<a/Quote%202 [x].pdf>)')
    expect(toggleEmbed('[](attachments/x.pdf)')).toBe('![](attachments/x.pdf)')
  })

  it('refuses a sized embed, and anything that is not a single link', () => {
    expect(toggleEmbed('![[photo.png|300]]')).toBeNull()
    expect(toggleEmbed('![[photo.png|A cat|300x200]]')).toBeNull()
    expect(toggleEmbed('[[photo.png|300]]')).toBeNull()
    expect(toggleEmbed('See [x](x.pdf)')).toBeNull()
    expect(toggleEmbed('')).toBeNull()
  })
})

describe('toggleFileBlock', () => {
  it('turns a chip into an image block and back, keeping its id and its bytes but the !', () => {
    for (const line of ['[x.pdf](attachments/x.pdf)', '[[photo.png]]', '[[photo.png|A cat]]']) {
      const chip = one(line)
      expect(chip.type).toBe('file')
      const embed = toggleFileBlock(chip)!
      expect([embed.type, embed.id, blocksToMarkdown([embed])]).toEqual(['image', chip.id, `!${line}`])
      const back = toggleFileBlock(embed)!
      expect([back.type, back.id, blocksToMarkdown([back])]).toEqual(['file', chip.id, line])
    }
  })

  it('refuses a sized embed, a web image and other blocks', () => {
    expect(toggleFileBlock(one('![[photo.png|300]]'))).toBeNull()
    expect(toggleFileBlock(one('![logo](https://example.com/logo.png)'))).toBeNull()
    expect(toggleFileBlock(one('Some text'))).toBeNull()
  })
})

describe('fileMenuItems', () => {
  const chip = one('[x.pdf](attachments/x.pdf)')
  it('gives a writer Edit, the switch, Open and Delete file; a reader Open only', () => {
    expect(fileMenuItems(chip, { readonly: false, open: true, deleteFile: true })).toEqual(['edit', 'showEmbed', 'open', 'deleteFile'])
    expect(fileMenuItems(one('![](a/b.png)'), { readonly: false, open: true, deleteFile: false })).toEqual(['edit', 'showLink', 'open'])
    expect(fileMenuItems(one('![[b.png|300]]'), { readonly: false, open: false, deleteFile: false })).toEqual(['edit'])
    expect(fileMenuItems(chip, { readonly: true, open: true, deleteFile: true })).toEqual(['open'])
  })
})

describe('editFileBlock', () => {
  it('writes the chip in its own form, and a wikilink that cannot hold the text as a Markdown link', () => {
    expect(editFileBlock(one('[x.pdf](attachments/x.pdf)'), 'The quote', 'attachments/Quote 2.pdf').raw).toBe('[The quote](<attachments/Quote 2.pdf>)')
    expect(editFileBlock(one('[[spec.pdf]]'), 'Spec', 'files/spec.pdf').raw).toBe('[[files/spec.pdf|Spec]]')
    expect(editFileBlock(one('[[spec.pdf|Spec]]'), '', 'spec.pdf').raw).toBe('[[spec.pdf]]')
    const md = editFileBlock(one('[[spec.pdf]]'), 'a [b]', 'spec.pdf')
    expect([md.raw, md.embed]).toEqual(['[a \\[b\\]](spec.pdf)', false])
  })

  const edit = (line: string, text: string | null, path: string | null) => {
    const block = one(line)
    return editFileBlock(block, text ?? block.alt!, path ?? block.url!).raw
  }

  it('keeps the title when the text or the path changes', () => {
    expect(edit('[x](a.pdf "T")', 'y', null)).toBe('[y](a.pdf "T")')
    expect(edit('[x](a.pdf "T")', null, 'b c.pdf')).toBe('[x](<b c.pdf> "T")')
    expect(edit('[x](<a b.pdf> \'T (1)\')', 'y', 'c.pdf')).toBe('[y](c.pdf \'T (1)\')')
    expect(edit('[x](a(1).pdf (T))', 'y', null)).toBe('[y](a(1).pdf (T))')
    expect(edit('[x](a.pdf "T")', null, '')).toBe('[x](<> "T")')
  })

  it('keeps the link text\'s inline formatting when only the path changes', () => {
    expect(edit('[The **spec**](x.pdf)', null, 'new.pdf')).toBe('[The **spec**](new.pdf)')
    expect(edit('[`a](b)` \\[c\\]](x.pdf)', null, 'new.pdf')).toBe('[`a](b)` \\[c\\]](new.pdf)')
  })
})
