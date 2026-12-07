// https://nuxt.com/docs/api/configuration/nuxt-config

/** Portable fluffmind-daemon base URL (empty = hosted / Nuxt vault API). */
const daemonUrl = process.env.NUXT_PUBLIC_DAEMON_URL?.trim() || ''
const authEnabled = process.env.AUTH_DISABLED !== 'true' && Boolean(process.env.DATABASE_URL)

export default defineNuxtConfig({
  compatibilityDate: '2025-07-15',
  // SPA (PLAN-043 R4a): `nuxi generate` output is embedded in the Rust binary; the Node
  // server still serves the same shell and the API until R8.
  ssr: false,
  // Skip anonymous telemetry consent prompt (blocks non-interactive builds).
  telemetry: false,
  devtools: { enabled: true },
  modules: [
    '@nuxt/eslint',
    '@unocss/nuxt',
    // `pages/dev/*` (the components demo, UI-2) exists in `nuxi dev` only, never in a build.
    (_options, nuxt) => {
      if (!nuxt.options.dev)
        nuxt.hook('pages:extend', pages => void pages.splice(0, pages.length, ...pages.filter(p => !p.path.startsWith('/dev/'))))
    },
  ],
  css: [
    // presetWind3 does not ship a preflight — without this, UA button chrome
    // (light gray fill + outset border) leaks through, especially in dark mode.
    '@unocss/reset/tailwind.css',
    '@fluffmind/design-system/src/tokens/fluffmind.css',
    '~/assets/css/fonts.css',
    '~/assets/css/app.css',
  ],
  build: {
    transpile: ['@fluffmind/editor-blocks', '@fluffmind/kanban', 'mermaid'],
  },
  postcss: {
    plugins: {
      // cssnano's colormin rewrites token values (#ffffff → #fff), so --fm-* variables
      // would no longer read as DESIGN.md / tokens.css say (parity tests compare them).
      cssnano: { preset: ['default', { colormin: false }] },
    },
  },
  vite: {
    // vue-i18n: Composition API only, no devtools hook in production (smaller bundle).
    define: {
      __VUE_I18N_FULL_INSTALL__: 'true',
      __VUE_I18N_LEGACY_API__: 'false',
      __INTLIFY_PROD_DEVTOOLS__: 'false',
    },
  },
  runtimeConfig: {
    public: {
      authEnabled,
      githubOAuthEnabled: Boolean(process.env.GITHUB_CLIENT_ID && process.env.GITHUB_CLIENT_SECRET),
      authPublicSignupEnabled: process.env.AUTH_PUBLIC_SIGNUP === 'true',
      // When set, note autosave prefers daemon PUT /v1/notes (portable, no Git API).
      daemonUrl,
    },
  },
  typescript: {
    strict: true
  },
  app: {
    head: {
      // Inter is self-hosted (assets/css/fonts.css): no font request leaves the instance.
      htmlAttrs: { lang: 'en' },
      script: [
        {
          // Applies a stored theme preference before Vue mounts, to avoid a flash of
          // the wrong theme. Kept out of useTheme.ts on purpose: this has to run
          // synchronously in <head>, before the app's own JS loads.
          innerHTML:
            "try{var t=localStorage.getItem('fluffmind-theme');if(t&&t!=='system')document.documentElement.setAttribute('data-theme',t)}catch(e){}",
          type: 'text/javascript'
        }
      ]
    }
  }
})
