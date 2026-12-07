import { i18n, restoreLocale } from '../composables/useLocale'

export default defineNuxtPlugin(async (nuxtApp) => {
  nuxtApp.vueApp.use(i18n)
  await restoreLocale()
})
