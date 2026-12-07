// Root ESLint config for the plain-TypeScript packages (packages/*).
// apps/web has its own eslint.config.mjs, generated via the official @nuxt/eslint module.
// @ts-check
import tseslint from 'typescript-eslint'

export default tseslint.config(
  {
    // prototypes/: throwaway UI prototypes (PRD-044), not linted, deleted after the redesign ships.
    ignores: ['**/dist/**', '**/.nuxt/**', '**/.output/**', 'apps/**', 'prototypes/**']
  },
  ...tseslint.configs.recommended,
  {
    files: ['packages/**/*.ts'],
    rules: {}
  }
)
