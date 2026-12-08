<script setup lang="ts">
// Minimal Settings → Appearance (UI-1): theme, language and the note width (UI-5). UI-9
// restyles it into the settings layout and adds "Open notes in".
import { FluffmindRadioGroup } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'
import { LOCALES, type Locale } from '../../composables/useLocale'
import type { ThemePreference } from '../../composables/useTheme'

const { t } = useI18n()
const { preference, setPreference } = useTheme()
const { locale, setLocale } = useLocale()
const noteWidth = useNoteWidth()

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
  <div class="md3-page flex flex-col gap-8">
    <h1 class="md3-display-sm">
      {{ t('appearance.title') }}
    </h1>

    <FluffmindRadioGroup
      :model-value="preference"
      :label="t('appearance.theme.label')"
      :options="themes.map(theme => ({ value: theme, label: themeLabel(theme) }))"
      @update:model-value="setPreference($event as ThemePreference)"
    />

    <FluffmindRadioGroup
      :model-value="locale"
      :label="t('appearance.language.label')"
      :options="LOCALES.map(code => ({ value: code, label: localeLabel(code), lang: code }))"
      @update:model-value="setLocale($event as Locale)"
    />

    <FluffmindRadioGroup
      :model-value="noteWidth"
      :label="t('appearance.noteWidth.label')"
      :options="[{ value: 'readable', label: t('appearance.noteWidth.readable') }, { value: 'full', label: t('appearance.noteWidth.full') }]"
      @update:model-value="noteWidth = $event === 'full' ? 'full' : 'readable'"
    />
  </div>
</template>
