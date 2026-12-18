// @ts-check
import vueI18n from '@intlify/eslint-plugin-vue-i18n'
import fluffmind, { rawParser } from '@fluffmind/design-system/eslint/no-raw-tokens.mjs'
import withNuxt from './.nuxt/eslint.config.mjs'

export default withNuxt(
  // Tokens only (DESIGN.md): raw colours / px fail everywhere in the app.
  {
    files: ['app/**/*.{ts,vue}'],
    plugins: { fluffmind },
    rules: { 'fluffmind/no-raw-tokens': 'error' },
  },
  {
    files: ['app/**/*.css'],
    languageOptions: { parser: rawParser },
    plugins: { fluffmind },
    rules: { 'fluffmind/no-raw-tokens': 'error' },
  },
  // ADR-030 § 1 (amended for card html-pages-edit): CodeMirror is the source views' only, and
  // only there: SourceEditor.vue, then HtmlEditor.vue (the HTML page editor), and utils/source-view/.
  {
    files: ['app/**/*.{ts,vue}'],
    ignores: ['app/components/shell/SourceEditor.vue', 'app/components/shell/HtmlEditor.vue', 'app/utils/source-view/**'],
    rules: {
      'no-restricted-imports': ['error', { patterns: [{
        group: ['@codemirror/*', '@lezer/*'],
        message: 'CodeMirror is imported only by SourceEditor.vue, HtmlEditor.vue and utils/source-view/ (ADR-030 § 1).',
      }] }],
    },
  },
  // i18n (PRD-044 decision 1): every UI string comes from i18n/<locale>.json.
  ...vueI18n.configs.recommended,
  {
    files: ['app/**/*.vue'],
    rules: {
      '@intlify/vue-i18n/no-raw-text': ['error', {
        attributes: { '/.+/': ['title', 'aria-label', 'placeholder', 'label', 'alt', 'description', 'confirm-label'] },
        // Symbols, punctuation and digits are not words to translate.
        ignorePattern: '^[\\s\\d\\p{P}\\p{S}]+$',
      }],
      '@intlify/vue-i18n/no-missing-keys': 'error',
      '@intlify/vue-i18n/no-missing-keys-in-other-locales': 'error',
      '@intlify/vue-i18n/no-v-html': 'error',
    },
  },
  // `pages/dev/*` exists in `nuxi dev` only (nuxt.config.ts): sample text, not product UI.
  {
    files: ['app/pages/dev/**/*.vue'],
    rules: { '@intlify/vue-i18n/no-raw-text': 'off' },
  },
  {
    files: ['i18n/*.json'],
    rules: { '@intlify/vue-i18n/no-missing-keys-in-other-locales': 'error' },
  },
  {
    settings: {
      'vue-i18n': { localeDir: './i18n/*.json', messageSyntaxVersion: '^11.0.0' },
    },
  },
)
