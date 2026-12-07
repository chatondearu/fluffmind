// The tokens file must carry the prototype's --fm-* values (DESIGN.md, UI-1), and the
// "System" dark block must equal the explicit dark theme.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'

const read = rel => readFileSync(new URL(rel, import.meta.url), 'utf8')
const tokens = read('./fluffmind.css')
const prototype = read('../../../../prototypes/ui-redesign/tokens.css')

/** `--fm-*` declarations of the first block whose selector is exactly `selector`. */
function block(css, selector) {
  const at = css.indexOf(`${selector} {`)
  assert.notEqual(at, -1, `missing block ${selector}`)
  const body = css.slice(at, css.indexOf('}', at))
  return Object.fromEntries([...body.matchAll(/(--fm-[\w-]+):\s*([^;]+);/g)].map(m => [m[1], m[2].trim()]))
}

const media = tokens.slice(tokens.indexOf('@media (prefers-color-scheme: dark)'))

test('light and dark values are the prototype values', () => {
  for (const selector of [':root', ':root[data-theme="dark"]']) {
    const ours = block(tokens, selector)
    for (const [name, value] of Object.entries(block(prototype, selector)))
      assert.equal(ours[name], value, `${selector} ${name}`)
  }
})

test('the prefers-color-scheme block equals the dark theme', () => {
  assert.deepEqual(block(media, ':root:not([data-theme="light"])'), block(tokens, ':root[data-theme="dark"]'))
})

test('every MD3 alias points at an --fm-* variable', () => {
  const aliases = [...tokens.matchAll(/(--md-[\w-]+):\s*([^;]+);/g)]
  assert.ok(aliases.length >= 30)
  for (const [, name, value] of aliases)
    assert.match(value, /^var\(--fm-[\w-]+\)$/, name)
})
