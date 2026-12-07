import { afterEach, describe, expect, it } from 'vitest'

import { parseNote, serializeNoteFile } from './parser'

describe('parseNote front matter engines', () => {
  const g = globalThis as { __fmPwned?: boolean }
  afterEach(() => {
    delete g.__fmPwned
  })

  it.each(['js', 'javascript', 'JS', 'JavaScript'])('never evaluates ---%s front matter', (lang) => {
    const raw = `---${lang}\n{ title: (globalThis.__fmPwned = true) }\n---\nbody\n`
    expect(() => parseNote(raw)).toThrow(/JavaScript front matter/)
    expect(g.__fmPwned).toBeUndefined()
  })

  it('never evaluates a ---js block in the body being serialized', () => {
    const body = '---js\n{ title: (globalThis.__fmPwned = true) }\n---\nbody\n'
    expect(() => serializeNoteFile(body, { tags: ['a'] })).toThrow(/JavaScript front matter/)
    expect(g.__fmPwned).toBeUndefined()
  })

  it('rejects js-yaml !!js/function tags', () => {
    expect(() => parseNote('---\nfn: !!js/function "function () { return 1 }"\n---\nbody\n')).toThrow()
  })

  it('still parses YAML and JSON front matter', () => {
    expect(parseNote('---\ntitle: Home\n---\nbody\n').frontmatter).toEqual({ title: 'Home' })
    expect(parseNote('---json\n{ "title": "Home" }\n---\nbody\n').frontmatter).toEqual({ title: 'Home' })
  })
})

describe('serializeNoteFile', () => {
  it('returns body-only content when frontmatter is empty', () => {
    expect(serializeNoteFile('# Hello\n', {})).toBe('# Hello\n')
  })

  it('round-trips frontmatter with parseNote', () => {
    const raw = serializeNoteFile('# Body\n', { tags: ['work'], status: 'draft' })
    const parsed = parseNote(raw)
    expect(parsed.content).toBe('# Body\n')
    expect(parsed.frontmatter).toEqual({ tags: ['work'], status: 'draft' })
  })

  it('preserves frontmatter when only body changes', () => {
    const initial = serializeNoteFile('v1', { tags: ['a'] })
    const parsed = parseNote(initial)
    const updated = serializeNoteFile('v2', parsed.frontmatter)
    expect(parseNote(updated).frontmatter).toEqual({ tags: ['a'] })
    expect(parseNote(updated).content.trimEnd()).toBe('v2')
  })
})
