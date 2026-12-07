import { usePreferredDark } from '@vueuse/core'

export type ThemePreference = 'light' | 'dark' | 'system'

const STORAGE_KEY = 'fluffmind-theme'

function applyTheme(pref: ThemePreference) {
  const root = document.documentElement
  if (pref === 'system') root.removeAttribute('data-theme')
  else root.setAttribute('data-theme', pref)
}

/**
 * Light/dark/system theme. "System" sets no data-theme attribute and lets
 * @media (prefers-color-scheme) decide (tokens/fluffmind.css). A tiny inline head
 * script (see nuxt.config.ts) applies the stored preference before Vue mounts, to
 * avoid a flash of the wrong theme.
 */
export function useTheme() {
  const preference = useState<ThemePreference>('theme-preference', () => 'system')
  const osDark = usePreferredDark()
  /** The theme on screen: the preference, or the OS one under "System". */
  const effective = computed<'light' | 'dark'>(() =>
    preference.value === 'system' ? (osDark.value ? 'dark' : 'light') : preference.value)

  function setPreference(pref: ThemePreference) {
    preference.value = pref
    if (import.meta.client) {
      applyTheme(pref)
      localStorage.setItem(STORAGE_KEY, pref)
    }
  }

  /** Sidebar Light/Dark toggle: an explicit choice, opposite of what is on screen. */
  function toggle() {
    setPreference(effective.value === 'dark' ? 'light' : 'dark')
  }

  onMounted(() => {
    const stored = localStorage.getItem(STORAGE_KEY) as ThemePreference | null
    if (stored) preference.value = stored
  })

  return { preference, effective, setPreference, toggle }
}
