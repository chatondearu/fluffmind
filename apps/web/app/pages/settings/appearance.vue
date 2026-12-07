<script setup lang="ts">
// Minimal Settings → Appearance (UI-1): theme and language. UI-9 restyles it into the
// settings layout and adds "Open notes in" and "Note width".
import { useI18n } from 'vue-i18n'
import { LOCALES, type Locale } from '../../composables/useLocale'
import type { ThemePreference } from '../../composables/useTheme'

const { t } = useI18n()
const { preference, setPreference } = useTheme()
const { locale, setLocale } = useLocale()

const themes: ThemePreference[] = ['system', 'light', 'dark']
const themeLabel = (theme: ThemePreference) => ({
  system: t('appearance.theme.system'),
  light: t('appearance.theme.light'),
  dark: t('appearance.theme.dark'),
})[theme]
// Each language is named in its own language (same text in every locale file).
const localeLabel = (code: Locale) => ({
  en: t('appearance.language.en'),
  fr: t('appearance.language.fr'),
})[code]
</script>

<template>
  <main class="md3-page flex flex-col gap-8">
    <h1 class="md3-display-sm">
      {{ t('appearance.title') }}
    </h1>

    <section class="flex flex-col gap-2">
      <h2 id="appearance-theme" class="md3-title-sm">
        {{ t('appearance.theme.label') }}
      </h2>
      <div role="radiogroup" aria-labelledby="appearance-theme" class="flex flex-col gap-1">
        <label v-for="theme in themes" :key="theme" class="flex items-center gap-2 md3-body-md">
          <input
            type="radio"
            name="theme"
            :value="theme"
            :checked="preference === theme"
            @change="setPreference(theme)"
          >
          {{ themeLabel(theme) }}
        </label>
      </div>
    </section>

    <section class="flex flex-col gap-2">
      <h2 id="appearance-language" class="md3-title-sm">
        {{ t('appearance.language.label') }}
      </h2>
      <div role="radiogroup" aria-labelledby="appearance-language" class="flex flex-col gap-1">
        <label v-for="code in LOCALES" :key="code" class="flex items-center gap-2 md3-body-md" :lang="code">
          <input
            type="radio"
            name="language"
            :value="code"
            :checked="locale === code"
            @change="setLocale(code)"
          >
          {{ localeLabel(code) }}
        </label>
      </div>
    </section>
  </main>
</template>
