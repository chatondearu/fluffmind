import { definePreset } from 'unocss'
import { unoColors } from './tokens/fluffmind.ts'

const v = (name: string) => `var(--fm-${name})`

// Without a `/N` modifier Uno writes `calc(var(--un-bg-opacity) * 100%)` (or `calc(1 * 100%)`),
// and browsers compute that color-mix() as `color(srgb …)`, not the token's `rgb(…)` the
// parity suite compares: unwrap it to the bare var. Cost: `bg-opacity-*` utilities do nothing.
const FULL_OPACITY_MIX = /color-mix\(in srgb, (var\(--[\w-]+\)) calc\((?:1|var\(--un-[\w-]+-opacity\)) \* 100%\), transparent\)/g

export const fluffmindPreset = definePreset(() => ({
  name: '@fluffmind/design-system',
  postprocess: (util) => {
    for (const entry of util.entries) {
      if (typeof entry[1] === 'string')
        entry[1] = entry[1].replace(FULL_OPACITY_MIX, '$1')
    }
  },
  theme: {
    colors: unoColors(),
    fontFamily: {
      sans: v('font-sans'),
      mono: v('font-mono'),
    },
    // DESIGN.md typography: `text-page-title`, `text-ui`, `text-caption`…
    fontSize: {
      'page-title': [v('text-page-title'), '1.2'],
      'display': [v('text-display'), '1.2'],
      'h1': [v('text-h1'), '1.25'],
      'h2': [v('text-h2'), '1.3'],
      'h3': [v('text-h3'), '1.4'],
      'body': [v('text-body'), '1.55'],
      'ui': [v('text-ui'), '1.5'],
      'caption': [v('text-caption'), '1.4'],
      'micro': [v('text-micro'), '1.4'],
    },
    borderRadius: {
      xs: v('radius-xs'),
      sm: v('radius-sm'),
      md: v('radius-md'),
      lg: v('radius-lg'),
      // The brief's largest radius is lg (cards, dialogs): the old MD3 xl / 2xl cards follow it.
      'xl': v('radius-lg'),
      '2xl': v('radius-lg'),
      full: v('radius-full'),
    },
    boxShadow: {
      'subtle': `${v('shadow-subtle')}, ${v('ring-dark')}`,
      'card': `${v('shadow-card')}, ${v('ring-dark')}`,
      'modal': `${v('shadow-modal')}, ${v('ring-dark')}`,
      // MD3 aliases, removed in UI-10.
      'md3-1': `${v('shadow-subtle')}, ${v('ring-dark')}`,
      'md3-2': `${v('shadow-card')}, ${v('ring-dark')}`,
    },
  },
  // The md3-* names stay until UI-10; their styles follow DESIGN.md (no pill nav rows).
  shortcuts: {
    'fm-page-title': 'text-page-title font-semibold tracking-tight text-ink font-sans',
    'md3-display-sm': 'text-h1 font-semibold text-ink font-sans',
    'md3-headline-sm': 'text-h2 font-semibold text-ink font-sans',
    'md3-title-md': 'text-body font-semibold text-ink font-sans',
    'md3-title-sm': 'text-ui font-medium text-ink font-sans',
    'md3-body-lg': 'text-body text-charcoal font-sans',
    'md3-body-md': 'text-ui text-charcoal font-sans',
    'md3-body-sm': 'text-caption text-slate font-sans',
    'md3-label-lg': 'text-ui font-medium text-slate font-sans',
    'md3-label-md': 'text-micro font-medium text-slate font-sans',
    // Focus: the app's global `:focus-visible` outline (2px `primary`), flush with the border.
    'md3-field': 'w-full rounded-md border border-border-input bg-canvas px-3 py-2 md3-body-md text-charcoal transition placeholder:text-placeholder focus-visible:outline-offset-0',
    'md3-card': 'rounded-lg border border-hairline bg-canvas shadow-subtle',
    'md3-card-outlined': 'rounded-lg border border-hairline bg-canvas',
    // text-left overrides the UA button default (text-align: center) so folder/
    // file labels stay left-aligned when ListItem renders as <button>.
    'md3-nav-item': 'flex min-w-0 items-center gap-2 rounded-sm px-2 py-1 text-left md3-body-md text-charcoal transition-colors hover:bg-surface-high',
    'md3-nav-item-active': 'bg-surface-high text-ink font-medium hover:bg-surface-high',
    'md3-menu': 'overflow-hidden rounded-md border border-hairline bg-canvas shadow-card',
    'md3-state-layer': 'relative overflow-hidden before:absolute before:inset-0 before:bg-ink before:opacity-0 before:transition-opacity hover:before:opacity-5',
    'md3-top-bar': 'sticky top-0 z-10 flex min-h-11 items-center gap-2 bg-canvas px-4',
    'md3-page': 'w-full max-w-4xl px-6 py-6 md:px-8 md:py-8',
    'md3-sidebar': 'flex h-full min-h-0 w-[var(--fm-sidebar-width)] shrink-0 flex-col border-r border-hairline bg-sidebar',
  },
}))
