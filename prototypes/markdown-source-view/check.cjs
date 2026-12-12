// PROTOTYPE self-check: `node prototypes/markdown-source-view/check.cjs`.
// Option B's mirror must keep every source line, byte for byte, or the caret drifts.
global.window = {}
require('./sample.js')
require('./overlay.js')
const src = window.SAMPLE
const html = window.highlightOverlay(src)
const lines = src.split('\n')
if (html.length !== lines.length) throw new Error('line count')
const strip = h => h.replace(/<[^>]+>/g, '').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&amp;/g, '&')
html.forEach((h, i) => { if (strip(h) !== lines[i]) throw new Error(`line ${i + 1}: ${strip(h)} !== ${lines[i]}`) })
console.log('ok', lines.length, 'lines')
