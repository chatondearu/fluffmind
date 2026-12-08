// https://nuxt.com/docs/api/configuration/nuxt-config

export default defineNuxtConfig({
  compatibilityDate: '2025-07-15',
  // SPA only (PLAN-043): `nuxi generate` output is embedded in the Rust binary, which
  // serves the API. There is no Nuxt server.
  ssr: false,
  // `nuxi dev` only: the API comes from a running `fluffmind serve`.
  nitro: {
    devProxy: {
      '/api': { target: `${process.env.FLUFFMIND_CORE_URL || 'http://127.0.0.1:8788'}/api`, changeOrigin: true },
    },
  },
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
