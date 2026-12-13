import { describe, expect, it } from 'vitest'

import { buildNoteSourceFile, noteSourceText, parseNoteSourceFile, splitNoteSource } from './note-source'

describe('Markdown mode frontmatter as written (PRD-049 D17)', () => {
  const text = '---\n# props\ntitle: \'Quoted\' # c\ntags: [a, b]\nlist:\n  - x\n---\n'

  it('shows the frontmatter as written while the properties still read as it', () => {
    const data = { title: 'Quoted', tags: ['a', 'b'], list: ['x'] }
    expect(noteSourceText({ ...data }, 'Body\n', { text, data })).toBe(`${text}Body\n`)
    // A property changed in Rendered mode since: rebuilt from the properties.
    expect(noteSourceText({ ...data, tags: ['a'] }, 'Body\n', { text, data }))
      .toBe('---\ntitle: Quoted\ntags: [a]\nlist: [x]\n---\nBody\n')
    expect(noteSourceText({}, 'Body', { text: '', data: {} })).toBe('Body')
    expect(noteSourceText(data, 'Body', null)).toBe(buildNoteSourceFile(data, 'Body'))
  })

  it('cuts the file where the binary does: the typed frontmatter, fences included, and the body', () => {
    expect(splitNoteSource(`${text}Body\n`)).toEqual({ frontmatterText: text, content: 'Body\n' })
    expect(splitNoteSource('﻿---json\n{"a": 1}\n---\r\n\nB')).toEqual({ frontmatterText: '---json\n{"a": 1}\n---\r\n', content: '\nB' })
    expect(splitNoteSource('Body')).toEqual({ frontmatterText: '', content: 'Body' })
    expect(splitNoteSource('---\na: 1\nnot closed')).toEqual({ frontmatterText: '', content: '---\na: 1\nnot closed' })
  })

  it('leaves the binary to refuse what only js-yaml 3 refuses (an unknown tag): the e2e relies on it', () => {
    expect(parseNoteSourceFile('---\nkind: !custom x\n---\n').error).toBeUndefined()
  })
})

describe('note-source utils', () => {
  it('builds and parses frontmatter with body', () => {
    const raw = buildNoteSourceFile({ tags: ['work'] }, '# Hello\n')
    expect(raw.startsWith('---\n')).toBe(true)
    expect(raw).not.toContain('Buffer')
    const parsed = parseNoteSourceFile(raw)
    expect(parsed.error).toBeUndefined()
    expect(parsed.frontmatter).toEqual({ tags: ['work'] })
    expect(parsed.content.trim()).toBe('# Hello')
  })

  it('writes lists of plain values the Foam way, nested ones as blocks', () => {
    expect(buildNoteSourceFile({ icon: '👋', tags: ['people', 'process'], status: 'draft' }, '# Onboarding\n'))
      .toBe('---\nicon: 👋\ntags: [people, process]\nstatus: draft\n---\n# Onboarding\n')
    expect(buildNoteSourceFile({ links: [{ a: 1 }] }, 'x')).toBe('---\nlinks:\n  - a: 1\n---\nx')
  })

  it('returns body unchanged when frontmatter is empty', () => {
    expect(buildNoteSourceFile({}, '# Only body\n')).toBe('# Only body\n')
  })

  it('parses notes without frontmatter', () => {
    const parsed = parseNoteSourceFile('# Hello\n\nworld')
    expect(parsed.error).toBeUndefined()
    expect(parsed.frontmatter).toEqual({})
    expect(parsed.content).toBe('# Hello\n\nworld')
  })

  it('returns parse error for invalid yaml', () => {
    const parsed = parseNoteSourceFile('---\nfoo: [1,\n---\nbody')
    expect(parsed.error).toBeTruthy()
    expect(parsed.content).toContain('body')
  })

  it('round-trips description and custom fields used by the properties panel', () => {
    const fm = {
      description: 'A note',
      tags: ['a', 'b'],
      status: 'draft',
    }
    const raw = buildNoteSourceFile(fm, 'Body line\n')
    const parsed = parseNoteSourceFile(raw)
    expect(parsed.error).toBeUndefined()
    expect(parsed.frontmatter).toEqual(fm)
    expect(parsed.content).toBe('Body line\n')
  })
})
