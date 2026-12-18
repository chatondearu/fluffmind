// Root ESLint config for the plain-TypeScript packages (packages/*).
// apps/web has its own eslint.config.mjs, generated via the official @nuxt/eslint module.
// @ts-check
import vueI18n from '@intlify/eslint-plugin-vue-i18n'
import tseslint from 'typescript-eslint'
import vueParser from 'vue-eslint-parser'
import fluffmind, { rawParser } from './packages/design-system/eslint/no-raw-tokens.mjs'

export default tseslint.config(
  {
    // prototypes/, spikes/: throwaway code, not linted, deleted once its decision is taken.
    ignores: ['**/dist/**', '**/.nuxt/**', '**/.output/**', 'apps/**', 'prototypes/**', 'spikes/**']
  },
  ...tseslint.configs.recommended,
  {
    files: ['packages/**/*.ts'],
    rules: {}
  },
  // Tokens only (DESIGN.md, UI-1): editor-blocks and the design-system components ship UI,
  // so raw colours / px fail there. The tokens folder is the one place values live.
  {
    files: ['packages/design-system/src/**/*.vue'],
    languageOptions: { parser: rawParser },
  },
  // i18n (PRD-044 decision 1, UI-5): the editor's strings come from the app's message files
  // (`editor.*`, through `useEditorT`), as `no-raw-text` enforces in apps/web.
  {
    files: ['packages/editor-blocks/src/**/*.vue'],
    languageOptions: { parser: vueParser, parserOptions: { parser: tseslint.parser, sourceType: 'module' } },
    plugins: { '@intlify/vue-i18n': vueI18n },
    rules: {
      '@intlify/vue-i18n/no-raw-text': ['error', {
        attributes: { '/.+/': ['title', 'aria-label', 'placeholder', 'label', 'alt', 'description'] },
        ignorePattern: '^[\\s\\d\\p{P}\\p{S}]+$',
      }],
    },
  },
  // ADR-030 § 1: CodeMirror is the app's Markdown source view only; no package imports it.
  {
    files: ['packages/**/*.ts', 'packages/editor-blocks/src/**/*.vue'],
    rules: {
      'no-restricted-imports': ['error', { patterns: [{
        group: ['@codemirror/*', '@lezer/*'],
        message: 'CodeMirror is imported only by apps/web SourceEditor.vue, HtmlEditor.vue and utils/source-view/ (ADR-030 § 1).',
      }] }],
    },
  },
  {
    files: ['packages/{editor-blocks,design-system}/src/**/*.{ts,vue}'],
    ignores: ['**/*.test.ts', 'packages/design-system/src/tokens/**'],
    plugins: { fluffmind },
    rules: { 'fluffmind/no-raw-tokens': 'error' }
  }
)
