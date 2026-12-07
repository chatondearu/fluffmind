// The preset's colours: a bare token var at full opacity, color-mix() with a modifier.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { createGenerator, presetWind3 } from 'unocss'
import { fluffmindPreset } from './uno-preset.ts'

test('full opacity is the bare token, /N keeps color-mix()', async () => {
  const uno = await createGenerator({ presets: [presetWind3(), fluffmindPreset()] })
  const { css } = await uno.generate('bg-primary text-error bg-scrim/40', { preflights: false })
  assert.match(css, /\.bg-primary\{[^}]*background-color:var\(--md-primary\);\}/)
  assert.match(css, /\.text-error\{[^}]*color:var\(--md-error\);\}/)
  assert.match(css, /\.bg-scrim\\\/40\{background-color:color-mix\(in srgb, var\(--md-scrim\) calc\(0\.4 \* 100%\), transparent\);\}/)
})
