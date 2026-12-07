import { createI18n } from 'vue-i18n'
import en from '../../i18n/en.json'

export type Locale = 'en' | 'fr'
export const LOCALES: Locale[] = ['en', 'fr']

const STORAGE_KEY = 'fluffmind-locale'

// PRD-044 decision 1: English default, French shipped. English is bundled; French is
// loaded on demand, so it does not weigh on the first load. A key missing in French
// falls back to English; lint `no-missing-keys-in-other-locales` reports it.
export const i18n = createI18n({
  legacy: false,
  locale: 'en' as Locale,
  fallbackLocale: 'en',
  // French is added by applyLocale(); typed here so `fr` is a known locale.
  messages: { en } as Record<Locale, typeof en>,
  missingWarn: false,
  fallbackWarn: false,
})

async function applyLocale(locale: Locale) {
  if (!i18n.global.availableLocales.includes(locale)) {
    // Lazy chunk: French never counts against the first load.
    const messages = await import('../../i18n/fr.json')
    i18n.global.setLocaleMessage('fr', messages.default)
  }
  i18n.global.locale.value = locale
  document.documentElement.setAttribute('lang', locale)
}

/** Applies the stored locale (plugin start). Unknown or missing = English. */
export async function restoreLocale() {
  let stored: string | null = null
  try {
    stored = localStorage.getItem(STORAGE_KEY)
  }
  catch {
    // Storage blocked (private mode): English.
  }
  await applyLocale(stored === 'fr' ? 'fr' : 'en')
}

/** Current locale and a switch that applies at once and is remembered (UI-9 owns the setting UI). */
export function useLocale() {
  const locale = computed(() => i18n.global.locale.value as Locale)

  async function setLocale(next: Locale) {
    await applyLocale(next)
    try {
      localStorage.setItem(STORAGE_KEY, next)
    }
    catch {
      // Storage blocked: the locale applies for this session only.
    }
  }

  return { locale, setLocale }
}
