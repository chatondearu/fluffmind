// Root ESLint config for the plain-TypeScript packages (packages/*).
// apps/web has its own eslint.config.mjs, generated via the official @nuxt/eslint module.
// @ts-check
import tseslint from 'typescript-eslint'
import fluffmind, { rawParser } from './packages/design-system/eslint/no-raw-tokens.mjs'

export default tseslint.config(
  {
    // prototypes/: throwaway UI prototypes (PRD-044), not linted, deleted after the redesign ships.
    ignores: ['**/dist/**', '**/.nuxt/**', '**/.output/**', 'apps/**', 'prototypes/**']
  },
  ...tseslint.configs.recommended,
  {
    files: ['packages/**/*.ts'],
    rules: {}
  },
  // Tokens only (DESIGN.md, UI-1): editor-blocks ships UI, so raw colours / px fail there.
  {
    files: ['packages/editor-blocks/src/**/*.vue'],
    languageOptions: { parser: rawParser },
  },
  {
    files: ['packages/editor-blocks/src/**/*.{ts,vue}'],
    ignores: ['**/*.test.ts'],
    plugins: { fluffmind },
    rules: { 'fluffmind/no-raw-tokens': 'error' }
  }
)
