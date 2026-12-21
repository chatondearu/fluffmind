import { describe, expect, it } from 'vitest'

import { diffLines, tooLargeToDiff } from './line-diff'

const MARKS = { same: ' ', removed: '-', added: '+' }
const show = (before: string, after: string) => diffLines(before, after).map(l => `${MARKS[l.kind]}${l.text}`)

describe('diffLines', () => {
  const table: [name: string, before: string, after: string, lines: string[]][] = [
    ['equal texts', 'a\nb\n', 'a\nb\n', [' a', ' b']],
    ['both empty', '', '', []],
    ['a line added', 'a\nc\n', 'a\nb\nc\n', [' a', '+b', ' c']],
    ['a line removed', 'a\nb\nc\n', 'a\nc\n', [' a', '-b', ' c']],
    ['a line changed', 'a\nb\nc\n', 'a\nB\nc\n', [' a', '-b', '+B', ' c']],
    ['two changes apart', 'a\nb\nc\nd\ne', 'A\nb\nc\nd\nE', ['-a', '+A', ' b', ' c', ' d', '-e', '+E']],
    ['from nothing', '', 'a\n', ['+a']],
    ['only the last newline', 'a', 'a\n', [' a', '+']],
  ]
  it.each(table)('%s', (_, before, after, lines) => {
    expect(show(before, after)).toEqual(lines)
  })

  it('rebuilds both sides of a moved block', () => {
    const before = 'one\ntwo\nthree\nfour\nfive'
    const after = 'four\nfive\none\nthree\nsix'
    const lines = diffLines(before, after)
    expect(lines.filter(l => l.kind !== 'added').map(l => l.text).join('\n')).toBe(before)
    expect(lines.filter(l => l.kind !== 'removed').map(l => l.text).join('\n')).toBe(after)
  })

  it('stays correct past the edit bound', () => {
    const before = Array.from({ length: 1500 }, (_, i) => `a${i}`).join('\n')
    const after = Array.from({ length: 1500 }, (_, i) => `b${i}`).join('\n')
    const lines = diffLines(before, after)
    expect(lines.filter(l => l.kind === 'removed')).toHaveLength(1500)
    expect(lines.filter(l => l.kind === 'added')).toHaveLength(1500)
  })
})

describe('tooLargeToDiff', () => {
  it('counts bytes, over 1 MiB on either side', () => {
    expect(tooLargeToDiff('a', 'a'.repeat(1024 * 1024))).toBe(false)
    expect(tooLargeToDiff('a', 'é'.repeat(600_000))).toBe(true)
  })
})
