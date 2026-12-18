import { defineConfig, presetIcons, presetWind3 } from 'unocss'
import { fluffmindPreset } from '@fluffmind/design-system'

// fluffmindPreset() only supplies the theme (tokens) and shortcuts — it needs a base
// preset like presetWind3 to actually provide the bg-/text-/border-/... utility
// rules that consult those theme colors. Icons: Lucide via `i-lucide-<name>`
// (PRD-044 decision 6), inlined at build time, so they work offline.
export default defineConfig({
  // Icons named only in .ts files (Uno scans components): the source view's fold and search
  // controls (utils/source-view/).
  safelist: ['i-lucide-chevron-down', 'i-lucide-chevron-right', 'i-lucide-chevron-up', 'i-lucide-user', 'i-lucide-x'],
  presets: [
    presetWind3(),
    fluffmindPreset(),
    presetIcons({
      extraProperties: { 'display': 'inline-block', 'vertical-align': 'middle', 'flex-shrink': '0' },
    }),
  ],
})
