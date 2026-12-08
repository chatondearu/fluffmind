import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'

import { dailyNote, expandFoamVariables, foamVariables, openDailyNote } from './daily-note'

const TEMPLATE = readFileSync(join(import.meta.dirname, 'fixtures/foam-vault/.foam/templates/daily-note.md'), 'utf8')
// Tuesday 8 December 2026, 09:05:03 local time (ISO week 50).
const NOW = new Date(2026, 11, 8, 9, 5, 3)

describe('today\'s note', () => {
  it('fills in Foam\'s date variables, both spellings, and leaves unknown ones', () => {
    const vars = foamVariables(NOW)
    expect(vars).toMatchObject({
      FOAM_DATE_YEAR: '2026',
      FOAM_DATE_YEAR_SHORT: '26',
      FOAM_DATE_MONTH: '12',
      FOAM_DATE_MONTH_NAME: 'December',
      FOAM_DATE_MONTH_NAME_SHORT: 'Dec',
      FOAM_DATE_DATE: '08',
      FOAM_DATE_DAY_NAME: 'Tuesday',
      FOAM_DATE_DAY_NAME_SHORT: 'Tue',
      FOAM_DATE_HOUR: '09',
      FOAM_DATE_MINUTE: '05',
      FOAM_DATE_SECOND: '03',
      FOAM_DATE_WEEK: '50',
      FOAM_TITLE: '2026-12-08',
    })
    expect(expandFoamVariables('$FOAM_DATE_YEAR-${FOAM_DATE_MONTH} $NOPE ${NOPE}', vars)).toBe('2026-12 $NOPE ${NOPE}')
    // ISO weeks across a year boundary: 1 January 2027 is in week 53 of 2026.
    expect(foamVariables(new Date(2027, 0, 1)).FOAM_DATE_WEEK).toBe('53')
  })

  it('creates the note from the vault\'s template at its filepath, without foam_template', () => {
    const { id, content } = dailyNote(TEMPLATE, NOW)
    expect(id).toBe('journal/2026/12-08')
    expect(content).toBe(
      '---\ntags: [daily]\ntype: Tuesday\n---\n'
      + '# Tuesday, December 08\n\nWeek 50 of 2026. Unknown: $NOT_A_FOAM_VARIABLE.\n\n## Tasks\n- [ ] \n',
    )
  })

  it('falls back to journal/YYYY-MM-DD.md with the journal tag', () => {
    expect(dailyNote(null, NOW)).toEqual({ id: 'journal/2026-12-08', content: '---\ntags: [journal]\n---\n# 2026-12-08\n\n- \n' })
    // A template with no filepath goes to the same place; its frontmatter goes once empty.
    expect(dailyNote('---\nfoam_template:\n  name: x\n---\n# $FOAM_TITLE\n', NOW))
      .toEqual({ id: 'journal/2026-12-08', content: '# 2026-12-08\n' })
  })

  it('never leaves the vault through the template\'s filepath', () => {
    for (const filepath of ['../outside.md', 'a/../../b.md', '/', 'a//b.md'])
      expect(dailyNote(`---\nfoam_template:\n  filepath: '${filepath}'\n---\nx\n`, NOW).id).toBe('journal/2026-12-08')
  })

  it('creates it once, then opens the one that exists', async () => {
    const files = new Map<string, string>()
    const api = {
      template: async () => TEMPLATE,
      create: async (id: string, content: string) => {
        if (files.has(id)) return false
        files.set(id, content)
        return true
      },
    }
    expect(await openDailyNote(api, NOW)).toEqual({ id: 'journal/2026/12-08', created: true })
    files.set('journal/2026/12-08', 'edited by hand')
    expect(await openDailyNote(api, NOW)).toEqual({ id: 'journal/2026/12-08', created: false })
    expect(files.get('journal/2026/12-08')).toBe('edited by hand')
  })
})
