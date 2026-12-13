// @vitest-environment happy-dom
// The editor chips and the source view against the body-tag table `cargo test` runs too
// (`parser.rs` `extract_tags`).
import { lineInlines, linePreview, parseMarkdownToDocument, writeInlinesToDom } from '@fluffmind/editor-blocks'
import type { PreviewLinks } from '@fluffmind/editor-blocks'
import { describe, expect, it } from 'vitest'

import table from '../fixtures/inline-tags.json'
import { createSourceView } from './index'

const preview: PreviewLinks = {
  resolve: () => null,
  noteHref: id => id,
  tagHref: tag => tag,
  tagColor: () => 'note',
}

const unique = (tags: string[]) => [...new Set(tags)]

function chipTags(markdown: string): string[] {
  return unique(parseMarkdownToDocument(markdown).blocks.flatMap((block) => {
    const el = document.createElement('div')
    writeInlinesToDom(el, lineInlines(block), linePreview(block, preview))
    return [...el.querySelectorAll<HTMLElement>('a.tag')].map(chip => chip.dataset.tag!)
  }))
}

function sourceTags(markdown: string): string[] {
  const parent = document.createElement('div')
  document.body.append(parent)
  const view = createSourceView({ parent, doc: markdown, readonly: true, label: 'Source', phrases: {}, onChange: () => {} })
  const tags = [...parent.querySelectorAll('.cm-tag')].map(mark => mark.textContent!.slice(1))
  view.destroy()
  parent.remove()
  return unique(tags)
}

describe('body tags', () => {
  it.each(table)('editor chips: $name', ({ markdown, tags }) => {
    expect(chipTags(markdown)).toEqual(tags)
  })

  it.each(table)('source view: $name', ({ markdown, tags }) => {
    expect(sourceTags(markdown)).toEqual(tags)
  })
})
