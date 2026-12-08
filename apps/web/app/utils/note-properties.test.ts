import { describe, expect, it } from 'vitest'

import { buildNoteSourceFile } from './note-source'
import { parseValue, propertyRows, valueText, withoutProperty, withProperty } from './note-properties'

describe('note properties', () => {
  const fm = { icon: '👋', tags: ['people', 'process'], status: 'draft', owner: 'Ada', count: 3 }

  it('lists every key but the icon', () => {
    expect(propertyRows(fm).map(([k]) => k)).toEqual(['tags', 'status', 'owner', 'count'])
  })

  it('edits a list as comma-separated text and keeps scalar types', () => {
    expect(valueText(fm.tags)).toBe('people, process')
    expect(parseValue('tags', 'people, process, ops ,')).toEqual(['people', 'process', 'ops'])
    expect(parseValue('related', 'a, b', ['x'])).toEqual(['a', 'b'])
    expect(parseValue('count', '4', 3)).toBe(4)
    expect(parseValue('done', 'true')).toBe(true)
    expect(parseValue('status', 'in review')).toBe('in review')
    expect(parseValue('list', '[a, b]')).toEqual(['a', 'b'])
    // Text YAML would read as a mapping or refuse stays text.
    expect(parseValue('note', 'a: b')).toBe('a: b')
    expect(parseValue('note', '[unclosed')).toBe('[unclosed')
  })

  it('adds, changes and removes keys in the YAML', () => {
    const added = withProperty(fm, 'due', parseValue('due', '2026-12-31'))
    const changed = withProperty(added, 'status', 'done')
    expect(buildNoteSourceFile(withoutProperty(changed, 'owner'), '')).toBe(
      '---\nicon: 👋\ntags: [people, process]\nstatus: done\ncount: 3\ndue: 2026-12-31\n---\n',
    )
  })
})
