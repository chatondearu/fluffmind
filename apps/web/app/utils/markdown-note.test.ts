import { describe, expect, it } from 'vitest'

import table from './fixtures/markdown-note-links.json'
import { resolveMarkdownNote } from './markdown-note'

describe('resolveMarkdownNote', () => {
  it.each(table.cases)('$case', (row) => {
    const found = resolveMarkdownNote(row.from, row.url, table.notes)
    if (!('id' in row)) {
      expect(found).toBeNull()
      return
    }
    expect(found).toEqual({ path: row.path, id: row.id })
  })
})
