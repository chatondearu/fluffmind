// WCAG 2.x contrast of the DESIGN.md text / background pairs, both themes (UI-1 a11y check).
// Text ≥ 4.5:1; large text, icons, input borders and the focus ring ≥ 3:1.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'

const css = readFileSync(new URL('./fluffmind.css', import.meta.url), 'utf8')

function theme(selector) {
  const at = css.indexOf(`${selector} {`)
  const body = css.slice(at, css.indexOf('}', at))
  return Object.fromEntries([...body.matchAll(/--fm-([\w-]+):\s*(#[0-9a-f]{6});/g)].map(m => [m[1], m[2]]))
}

function luminance(hex) {
  const [r, g, b] = [1, 3, 5].map(i => Number.parseInt(hex.slice(i, i + 2), 16) / 255)
    .map(c => c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4)
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}

function contrast(a, b) {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x)
  return (hi + 0.05) / (lo + 0.05)
}

const TEXT = 4.5
const UI = 3
const tags = ['gray', 'orange', 'yellow', 'green', 'blue', 'purple', 'pink', 'red']
const PAIRS = [
  ...['ink', 'charcoal', 'slate'].flatMap(fg => ['canvas', 'sidebar', 'surface', 'surface-high'].map(bg => [fg, bg, TEXT])),
  ['link', 'canvas', TEXT],
  ['success', 'canvas', TEXT],
  ['warning', 'canvas', TEXT],
  ['error', 'canvas', TEXT],
  ['on-primary', 'primary', TEXT],
  ['on-primary-container', 'primary-container', TEXT],
  ['steel', 'canvas', UI],
  ['border-input', 'canvas', UI],
  ['primary', 'canvas', UI],
  ...tags.map(tag => [`tag-${tag}-fg`, `tag-${tag}-bg`, TEXT]),
  // DESIGN.md `syntax` (ADR-030): every role is `code`-size text on `canvas` and on `surface`
  // (current line, fences).
  ...syntaxColours().flatMap(fg => ['canvas', 'surface'].map(bg => [fg, bg, TEXT])),
]

/** The colour tokens the DESIGN.md `syntax` table names (`fence-bg`, `current-line`, `selection` are fills). */
function syntaxColours() {
  const design = readFileSync(new URL('../../../../DESIGN.md', import.meta.url), 'utf8')
  const table = design.slice(design.indexOf('\nsyntax:'), design.indexOf('\ntypography:'))
  const roles = [...table.matchAll(/^ {2}([\w-]+): ([\w-]+)/gm)]
    .filter(m => !['fence-bg', 'current-line', 'selection'].includes(m[1]))
  return [...new Set(roles.map(m => m[2]))]
}

for (const [name, selector] of [['light', ':root'], ['dark', ':root[data-theme="dark"]']]) {
  test(`contrast of the brief pairs, ${name} theme`, () => {
    const t = theme(selector)
    const light = theme(':root')
    const failures = PAIRS.map(([fg, bg, min]) => {
      const ratio = contrast(t[fg] ?? light[fg], t[bg] ?? light[bg])
      return { pair: `${fg} on ${bg}`, ratio: Math.round(ratio * 100) / 100, min }
    }).filter(p => p.ratio < p.min)
    assert.deepEqual(failures, [])
  })
}

test('the syntax pairs come from DESIGN.md', () => {
  assert.deepEqual(['charcoal', 'primary', 'slate', 'link-pressed', 'tag-yellow-fg', 'ink'].filter(c => !syntaxColours().includes(c)), [])
})

test('placeholder is readable on canvas (slate light, steel dark)', () => {
  assert.ok(contrast(theme(':root').slate, theme(':root').canvas) >= TEXT)
  const dark = theme(':root[data-theme="dark"]')
  assert.ok(contrast(dark.steel, dark.canvas) >= TEXT)
})
