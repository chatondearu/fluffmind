// ESLint plugin `fluffmind`: rule `no-raw-tokens` (DESIGN.md § Rules for agents, UI-1).
// Raw colours and raw px belong in the tokens file only (src/tokens/fluffmind.css).
// It reads the file text, so one rule covers `.vue` styles and templates (static and
// bound `:style`), `.css` files (through `rawParser`), Uno arbitrary values in scripts
// (`bg-[#fff]`, `p-[13px]`) and raw colours in scripts (`.ts`, `<script>` blocks).

const COLOUR = /#[0-9a-f]{3,8}\b|\b(?:rgba?|hsla?)\(/gi
const PX = /(?<![\w.-])-?(?:\d*\.)?\d+px\b/g
const UNO_ARBITRARY = /[\w:-]+-\[[^\]\s]*?(?:#[0-9a-f]{3,8}|(?:rgba?|hsla?)\(|\dpx)[^\]\s]*\]/gi

const blank = s => s.replace(/[^\n]/g, ' ')

/** Same text with CSS / HTML comments blanked out (offsets kept). */
function stripComments(text) {
  return text.replace(/\/\*[\s\S]*?\*\//g, blank).replace(/<!--[\s\S]*?-->/g, blank)
}

/** [start, end) ranges of the `<style>` contents of a Vue SFC. */
function styleRanges(text) {
  const ranges = []
  for (const m of text.matchAll(/<style\b[^>]*>([\s\S]*?)<\/style>/g))
    ranges.push([m.index + m[0].indexOf('>') + 1, m.index + m[0].length - '</style>'.length])
  return ranges
}

/** [start, end) ranges of `<script>` contents of a Vue SFC. */
function scriptRanges(text) {
  const ranges = []
  for (const m of text.matchAll(/<script\b[^>]*>([\s\S]*?)<\/script>/g))
    ranges.push([m.index + m[0].indexOf('>') + 1, m.index + m[0].length - '</script>'.length])
  return ranges
}

/** [start, end) ranges of `style="…"`, `:style="…"` and `v-bind:style="…"` attribute values. */
function styleAttrRanges(text) {
  const ranges = []
  for (const m of text.matchAll(/\s(?::|v-bind:)?style\s*=\s*(["'])([\s\S]*?)\1/g)) {
    const start = m.index + m[0].indexOf(m[1]) + 1
    ranges.push([start, start + m[2].length])
  }
  return ranges
}

/** Problems as { index, value, kind } for a file name and its text. */
export function findRawTokens(filename, rawText) {
  const text = stripComments(rawText)
  const found = []
  const scan = (re, from, to, kind) => {
    for (const m of text.slice(from, to).matchAll(re))
      found.push({ index: from + m.index, value: m[0], kind })
  }
  const scanCss = (from, to) => {
    scan(COLOUR, from, to, 'colour')
    scan(PX, from, to, 'px')
  }
  if (filename.endsWith('.css')) {
    scanCss(0, text.length)
    return found
  }
  const vue = filename.endsWith('.vue')
  if (vue) {
    for (const [from, to] of [...styleRanges(text), ...styleAttrRanges(text)])
      scanCss(from, to)
  }
  // Scripts: colours only (computed px positions are fine); `//` comments are skipped.
  const code = text.replace(/(^|\s)\/\/[^\n]*/g, blank)
  for (const [from, to] of vue ? scriptRanges(text) : [[0, text.length]]) {
    for (const m of code.slice(from, to).matchAll(COLOUR))
      found.push({ index: from + m.index, value: m[0], kind: 'colour' })
  }
  scan(UNO_ARBITRARY, 0, text.length, 'arbitrary')
  // A colour inside an arbitrary value is reported once, as the arbitrary value.
  const arbitrary = found.filter(f => f.kind === 'arbitrary')
  return found
    .filter(f => f.kind === 'arbitrary' || !arbitrary.some(a => f.index >= a.index && f.index < a.index + a.value.length))
    .sort((a, b) => a.index - b.index)
}

const MESSAGES = {
  colour: 'Raw colour "{{value}}": use a --fm-* token (or its Uno class), see DESIGN.md.',
  px: 'Raw px value "{{value}}": use a --fm-* token (or its Uno class), see DESIGN.md.',
  arbitrary: 'Uno arbitrary value "{{value}}" with a raw colour or px: use a token class, see DESIGN.md.',
}

const noRawTokens = {
  meta: {
    type: 'problem',
    docs: { description: 'Raw colours and px only in the design-system tokens file' },
    messages: MESSAGES,
    schema: [],
  },
  create(context) {
    return {
      Program() {
        const source = context.sourceCode
        for (const { index, value, kind } of findRawTokens(context.filename, source.text)) {
          context.report({
            loc: { start: source.getLocFromIndex(index), end: source.getLocFromIndex(index + value.length) },
            messageId: kind,
            data: { value },
          })
        }
      },
    }
  },
}

/** Parser for files ESLint cannot parse (`.css`, `.vue` outside the Nuxt app): an empty program. */
export const rawParser = {
  meta: { name: 'fluffmind-raw' },
  parseForESLint(text) {
    const lines = text.split('\n')
    return {
      ast: {
        type: 'Program',
        body: [],
        sourceType: 'module',
        comments: [],
        tokens: [],
        range: [0, text.length],
        loc: { start: { line: 1, column: 0 }, end: { line: lines.length, column: lines.at(-1).length } },
      },
      visitorKeys: { Program: [] },
    }
  },
}

export default {
  meta: { name: 'fluffmind' },
  rules: { 'no-raw-tokens': noRawTokens },
}
