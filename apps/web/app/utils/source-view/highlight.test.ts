import { describe, expect, it } from 'vitest'

import { highlightLines } from './highlight'

const joined = (lines: { text: string }[][]) => lines.map(line => line.map(token => token.text).join('')).join('\n')
const roleOf = (lines: { text: string, role: string }[][], text: string) => lines.flat().find(token => token.text === text)?.role

describe('highlightLines', () => {
  it('colours TypeScript by the syntax roles, one array per line, the text unchanged', async () => {
    const code = 'const answer: number = 42 // the answer\nfunction greet(name: string) {\n  return `hi ${name}`\n}'
    const lines = (await highlightLines(code, 'ts'))!
    expect(lines).toHaveLength(4)
    expect(joined(lines)).toBe(code)
    expect(roleOf(lines, 'const')).toBe('keyword')
    expect(roleOf(lines, 'number')).toBe('type')
    expect(roleOf(lines, '42')).toBe('number')
    expect(roleOf(lines, '// the answer')).toBe('comment')
    expect(roleOf(lines, 'greet')).toBe('function')
  })

  it('colours YAML keys and values', async () => {
    const code = 'title: "Hello"\n# a comment\n'
    const lines = (await highlightLines(code, 'yaml'))!
    expect(joined(lines)).toBe(code)
    expect(roleOf(lines, 'title')).toBe('key')
    expect(roleOf(lines, '"Hello"')).toBe('string')
    expect(roleOf(lines, '# a comment')).toBe('comment')
  })

  it('answers null for a missing or unknown language', async () => {
    expect(await highlightLines('x', null)).toBeNull()
    expect(await highlightLines('x', '')).toBeNull()
    expect(await highlightLines('x', 'no-such-language')).toBeNull()
  })
})
