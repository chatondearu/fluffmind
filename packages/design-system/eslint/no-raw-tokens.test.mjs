// Fixtures for `fluffmind/no-raw-tokens`: a raw colour or px fails, a token passes.
import { describe, it } from 'node:test'
import { RuleTester } from 'eslint'
import plugin, { rawParser } from './no-raw-tokens.mjs'

RuleTester.describe = describe
RuleTester.it = it
RuleTester.itOnly = it.only

const rule = plugin.rules['no-raw-tokens']
const raw = new RuleTester({ languageOptions: { parser: rawParser } })
const js = new RuleTester()

raw.run('no-raw-tokens (.css, .vue)', rule, {
  valid: [
    { filename: 'a.css', code: 'body { color: var(--fm-charcoal); padding: var(--fm-space-md); }' },
    { filename: 'a.css', code: '/* was #6b7280, 12px */ .a { margin: 1rem; }' },
    { filename: 'a.vue', code: '<template><div class="bg-canvas text-slate p-4 max-h-[70vh] w-[var(--fm-sidebar-width)]" /></template>\n<style scoped>.a { color: var(--fm-slate); }</style>' },
    // An anchor link in a template is not a style.
    { filename: 'a.vue', code: '<template><a href="#abc">x</a></template>' },
    // A bound style built from tokens and computed px positions.
    { filename: 'a.vue', code: '<template><div :style="{ color: \'var(--fm-slate)\', top: `${y}px` }" /></template>' },
    { filename: 'a.vue', code: '<script setup lang="ts">\n// was #6b7280\nconst c = \'var(--fm-primary)\'\n</script>' },
  ],
  invalid: [
    { filename: 'a.css', code: 'body { color: #6b7280; }', errors: [{ messageId: 'colour' }] },
    { filename: 'a.css', code: '.a { background: rgba(0, 0, 0, 0.4); }', errors: [{ messageId: 'colour' }] },
    { filename: 'a.css', code: '.a { padding: 13px; }', errors: [{ messageId: 'px' }] },
    { filename: 'a.vue', code: '<template><div /></template>\n<style>.a { color: var(--md-x, #6b7280); }</style>', errors: [{ messageId: 'colour' }] },
    { filename: 'a.vue', code: '<template><div style="margin: 3px" /></template>', errors: [{ messageId: 'px' }] },
    { filename: 'a.vue', code: '<template><div class="bg-[#fff] p-[13px]" /></template>', errors: [{ messageId: 'arbitrary' }, { messageId: 'arbitrary' }] },
    { filename: 'a.vue', code: '<template><div class="text-[rgb(1,2,3)] hover:w-[calc(100%-12px)]" /></template>', errors: [{ messageId: 'arbitrary' }, { messageId: 'arbitrary' }] },
    // Bound styles are styles too.
    { filename: 'a.vue', code: '<template><div :style="{ color: \'#6b7280\' }" /></template>', errors: [{ messageId: 'colour' }] },
    { filename: 'a.vue', code: '<template><div v-bind:style="{ padding: \'12px\' }" /></template>', errors: [{ messageId: 'px' }] },
    // Raw colours in a script block.
    { filename: 'a.vue', code: '<script setup lang="ts">\nconst fill = \'#5645d4\'\n</script>\n<template><div /></template>', errors: [{ messageId: 'colour' }] },
  ],
})

js.run('no-raw-tokens (scripts)', rule, {
  valid: [
    { filename: 'a.ts', code: 'const c = "bg-tag-blue-bg text-tag-blue-fg"' },
    // Computed positions in scripts are not spacing tokens.
    { filename: 'a.ts', code: 'const style = { top: "0px" }' },
    { filename: 'a.ts', code: '// was #6b7280\nconst url = "https://example.org/a"' },
  ],
  invalid: [
    { filename: 'a.ts', code: 'const c = "bg-[#5645d4]"', errors: [{ messageId: 'arbitrary' }] },
    { filename: 'a.ts', code: 'const c = `gap-[6px] ${x}`', errors: [{ messageId: 'arbitrary' }] },
    { filename: 'a.ts', code: 'const edge = "#e5e3df"', errors: [{ messageId: 'colour' }] },
    { filename: 'a.ts', code: 'ctx.fillStyle = "rgba(0, 0, 0, 0.4)"', errors: [{ messageId: 'colour' }] },
  ],
})
