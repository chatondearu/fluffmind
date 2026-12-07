// Names of the --fm-* colour tokens of tokens/fluffmind.css (DESIGN.md front matter).
// The values live only in the CSS file; Uno classes point at the variables.

export const FM_TAG_NAMES = ['gray', 'orange', 'yellow', 'green', 'blue', 'purple', 'pink', 'red'] as const

export const FM_COLOR_TOKENS = [
  'primary',
  'on-primary',
  'primary-pressed',
  'primary-container',
  'on-primary-container',
  'link',
  'link-pressed',
  'canvas',
  'sidebar',
  'surface',
  'surface-high',
  'surface-highest',
  'hairline',
  'border-input',
  'ink',
  'charcoal',
  'slate',
  'steel',
  'stone',
  'success',
  'warning',
  'error',
  'scrim',
  'placeholder',
  ...FM_TAG_NAMES.flatMap(tag => [`tag-${tag}-bg`, `tag-${tag}-fg`]),
] as const

// Old MD3 role names, aliased to --fm-* variables in tokens/fluffmind.css until UI-10.
export const MD3_ALIAS_ROLES = [
  'primary',
  'on-primary',
  'primary-container',
  'on-primary-container',
  'secondary',
  'on-secondary',
  'secondary-container',
  'on-secondary-container',
  'tertiary',
  'on-tertiary',
  'tertiary-container',
  'on-tertiary-container',
  'error',
  'on-error',
  'error-container',
  'on-error-container',
  'background',
  'on-background',
  'surface',
  'on-surface',
  'surface-variant',
  'on-surface-variant',
  'outline',
  'outline-variant',
  'shadow',
  'scrim',
  'inverse-surface',
  'inverse-on-surface',
  'inverse-primary',
  'surface-container-lowest',
  'surface-container-low',
  'surface-container',
  'surface-container-high',
  'surface-container-highest',
] as const

/**
 * Uno colour values: `color-mix()` over the variable so `/50` opacity modifiers work
 * (see packages/design-system/AGENTS.md). MD3 aliases win on a shared name: `surface`
 * stays the old role (canvas) until UI-10; the --fm-surface fill is `surface-container`.
 */
export function unoColors(): Record<string, string> {
  const mix = (v: string) => `color-mix(in srgb, var(${v}) calc(%alpha * 100%), transparent)`
  return {
    ...Object.fromEntries(FM_COLOR_TOKENS.map(name => [name, mix(`--fm-${name}`)])),
    ...Object.fromEntries(MD3_ALIAS_ROLES.map(role => [role, mix(`--md-${role}`)])),
  }
}
