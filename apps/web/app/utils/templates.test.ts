import { describe, expect, it } from 'vitest'

import { fromTemplate } from './daily-note'
import { expandTemplate, templatesOf } from './templates'

// Tuesday 8 December 2026, 09:05:03 local time (ISO week 50).
const NOW = new Date(2026, 11, 8, 9, 5, 3)
const en = (text: string, now = NOW) => expandTemplate(text, { title: 'Untitled', now, locale: 'en' })
const fr = (text: string, now = NOW) => expandTemplate(text, { title: 'Sans titre', now, locale: 'fr' })

describe('templatesOf', () => {
  it('names each file without .md and sorts by that name, then path (D8)', () => {
    expect(templatesOf([{ path: 'templates/Meeting.md' }, { path: 'templates/z/Bug.md' }, { path: 'templates/a/Meeting.md' }])).toEqual([
      { path: 'templates/z/Bug.md', name: 'Bug' },
      { path: 'templates/a/Meeting.md', name: 'Meeting' },
      { path: 'templates/Meeting.md', name: 'Meeting' },
    ])
  })
})

describe('expandTemplate', () => {
  it('fills Obsidian\'s title, date and time', () => {
    expect(en('{{title}} {{date}} {{time}}')).toBe('Untitled 2026-12-08 09:05')
    expect(en('{{date:}} {{time:HH[h]mm}}')).toBe('2026-12-08 09h05')
  })

  it('reads each format token', () => {
    expect(en('{{date:YYYY YY MM M DD D Do}}')).toBe('2026 26 12 12 08 8 8th')
    expect(en('{{date:MMMM MMM dddd ddd}}')).toBe('December Dec Tuesday Tue')
    expect(en('{{time:HH H hh h mm ss A a WW W}}')).toBe('09 9 09 9 05 03 AM am 50 50')
    expect(en('{{time:H hh h A a}}', new Date(2026, 11, 8, 0, 0))).toBe('0 12 12 AM am')
    expect(en('{{time:H h A}}', new Date(2026, 11, 8, 13, 0))).toBe('13 1 PM')
    expect(en('{{date:X}}')).toBe(String(Math.floor(NOW.getTime() / 1000)))
    expect(en('{{date:W}}', new Date(2027, 0, 1))).toBe('53')
    for (const [day, text] of [[1, '1st'], [2, '2nd'], [3, '3rd'], [11, '11th'], [12, '12th'], [13, '13th'], [22, '22nd']] as const)
      expect(en('{{date:Do}}', new Date(2026, 11, day))).toBe(text)
  })

  it('names months and days in the app locale, and keeps [literal] text', () => {
    expect(fr('{{date:dddd D MMMM YYYY}}')).toBe('mardi 8 décembre 2026')
    expect(fr('{{date:ddd MMM Do}}')).toBe('mar. déc. 8')
    expect(fr('{{date:Do}}', new Date(2026, 11, 1))).toBe('1er')
    expect(en('{{date:[Day] D [of the YYYY]}}')).toBe('Day 8 of the YYYY')
  })

  it('fills Foam variables, braced or bare, with the title; names stay English', () => {
    expect(fr('$FOAM_TITLE ${FOAM_DATE_YEAR} $FOAM_DATE_MONTH_NAME')).toBe('Sans titre 2026 December')
    expect(en('$FOAM_SLUG')).toBe('untitled')
    expect(en('[$FOAM_SELECTED_TEXT]')).toBe('[]')
  })

  it('turns a tabstop into its default, or nothing', () => {
    expect(en('a$1b ${2} ${3:later} ${4:$FOAM_TITLE} ${5:{{date}}}')).toBe('ab  later Untitled 2026-12-08')
    expect(en('${1:${FOAM_TITLE}} ${2:a ${FOAM_DATE_YEAR} b}')).toBe('Untitled a 2026 b')
  })

  it('leaves unknown names as written and never expands a value again', () => {
    const unknown = '{{weather}} {{ title }} $NOPE ${NOPE} $ {single}'
    expect(en(unknown)).toBe(unknown)
    expect(expandTemplate('{{title}}', { title: '$1 {{date}}', now: NOW, locale: 'en' })).toBe('$1 {{date}}')
  })

  it('expands inside the frontmatter, unquoted', () => {
    expect(en('---\ndate: {{date}}\n---\n# {{title}}\n')).toBe('---\ndate: 2026-12-08\n---\n# Untitled\n')
  })
})

describe('fromTemplate', () => {
  it('drops foam_template and keeps the other keys, a title included (D7)', () => {
    const template = '---\ndate: 2026-12-08\ntags: [meeting]\ntitle: Weekly\nfoam_template:\n  name: M\n---\n# Untitled\n'
    expect(fromTemplate(template).content).toBe('---\ndate: 2026-12-08\ntags: [meeting]\ntitle: Weekly\n---\n# Untitled\n')
  })

  it('drops a frontmatter left empty', () => {
    expect(fromTemplate('---\nfoam_template:\n  name: M\n---\n# x\n').content).toBe('# x\n')
  })

  it('keeps a text without foam_template byte for byte', () => {
    for (const text of ['# x\n', '---\ntags:    [a]   # kept\n---\nbody', '---\n: : broken\n---\n'])
      expect(fromTemplate(text).content).toBe(text)
  })
})
