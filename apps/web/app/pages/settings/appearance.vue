<script setup lang="ts">
// Settings → Appearance (UI-1's page, restyled by UI-9): theme, language (PRD-044 decision 1),
// the vault's default view and the note width.
import { FluffmindRadioGroup, type SelectOption } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'
import { LOCALES, type Locale } from '../../composables/useLocale'
import { MOD } from '../../composables/useShell'
import type { ThemePreference } from '../../composables/useTheme'

const { t } = useI18n()
const mobile = useMobile()
const { preference, setPreference } = useTheme()
const { locale, setLocale } = useLocale()
const noteWidth = useNoteWidth()
const viewMode = useViewMode(useVaultId())
const { android } = useVaults()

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

interface Row { title: string, help: string, value: string, options: SelectOption[], set: (value: string) => void }
const rows = computed<Row[]>(() => [
  {
    title: t('appearance.theme.label'),
    help: t('settings.appearance.themeHelp'),
    value: preference.value,
    options: themes.map(theme => ({ value: theme, label: themeLabel(theme) })),
    set: v => setPreference(v as ThemePreference),
  },
  {
    title: t('appearance.language.label'),
    help: t(android.value ? 'phone.settings.appearance.languageHelp' : 'settings.appearance.languageHelp'),
    value: locale.value,
    options: LOCALES.map(code => ({ value: code, label: localeLabel(code), lang: code })),
    set: v => setLocale(v as Locale),
  },
  {
    title: t('settings.appearance.openIn'),
    // No top bar on mobile: the switch is in the bottom bar.
    help: mobile.value ? t('settings.appearance.openInHelpMobile') : t('settings.appearance.openInHelp', { key: `${MOD}⇧M` }),
    value: viewMode.value,
    options: [{ value: 'rendered', label: t('settings.appearance.rendered') }, { value: 'markdown', label: t('settings.appearance.markdown') }],
    set: (v) => { viewMode.value = v === 'markdown' ? 'markdown' : 'rendered' },
  },
  {
    title: t('appearance.noteWidth.label'),
    help: t('settings.appearance.noteWidthHelp'),
    value: noteWidth.value,
    options: [{ value: 'readable', label: t('appearance.noteWidth.readable') }, { value: 'full', label: t('appearance.noteWidth.full') }],
    set: (v) => { noteWidth.value = v === 'full' ? 'full' : 'readable' },
  },
])
</script>

<template>
  <div>
    <h1>{{ t('appearance.title') }}</h1>
    <div v-for="(row, i) in rows" :key="i" class="setting">
      <div>
        <div class="setting-title">
          {{ row.title }}
        </div>
        <p class="help">
          {{ row.help }}
        </p>
      </div>
      <FluffmindRadioGroup :model-value="row.value" :label="row.title" label-hidden :options="row.options" @update:model-value="row.set" />
    </div>
  </div>
</template>
