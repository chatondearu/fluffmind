<script setup lang="ts">
// Settings → About (card android-8), in the Android app only (`useSettings`): the privacy policy,
// which opens in the browser, and the licences of what this build is made of
// (`/licences.json`, written by `android/build-rust.sh`).
import { useI18n } from 'vue-i18n'

import { licenceGroups, parseLicences, privacyUrl, sourceUrl, type Licences } from '../../utils/about'

const { t, locale } = useI18n()

const list = ref<Licences | null>(null)
const failed = ref(false)
onMounted(async () => {
  list.value = parseLicences(await $fetch('/licences.json').catch(() => null))
  failed.value = !list.value
})
const groups = computed(() => list.value ? licenceGroups(list.value) : [])

// A text is put in the page only once its package is opened: there are hundreds.
const opened = reactive(new Set<string>())
</script>

<template>
  <div>
    <h1>{{ t('settings.about.title') }}</h1>
    <div class="setting">
      <div>
        <!-- Also the section's icon (useSettings.ts): Uno only generates icons named in a .vue file. -->
        <div class="setting-title inline-flex items-center gap-2">
          <span class="i-lucide-info icon" aria-hidden="true" />{{ t('settings.about.privacy') }}
        </div>
        <p class="help">
          {{ t('settings.about.privacyHelp') }}
        </p>
      </div>
      <a class="licence-link" data-testid="privacy-link" :href="privacyUrl(locale)" target="_blank" rel="noopener noreferrer">
        {{ t('settings.about.privacyOpen') }}
      </a>
    </div>
    <h2>{{ t('settings.about.licences') }}</h2>
    <p class="help">
      {{ t('settings.about.licencesHelp') }}
    </p>
    <p v-if="failed" class="help">
      {{ t('settings.about.loadFailed') }}
    </p>
    <p v-else-if="!list" class="help">
      {{ t('settings.about.loading') }}
    </p>
    <section v-for="group in groups" :key="group.kind" :data-testid="`licences-${group.kind}`">
      <h2>{{ t(`settings.about.groups.${group.kind}`) }}</h2>
      <details
        v-for="p in group.packages"
        :key="`${p.name} ${p.version}`"
        class="licence"
        @toggle="opened.add(`${p.name} ${p.version}`)"
      >
        <summary>
          <span class="licence-name">{{ p.name }} {{ p.version }}</span>
          <span class="help">{{ p.license || t('settings.about.seeText') }}</span>
        </summary>
        <template v-if="opened.has(`${p.name} ${p.version}`)">
          <a v-if="sourceUrl(p.source)" class="licence-link" :href="sourceUrl(p.source)!" target="_blank" rel="noopener noreferrer">
            {{ t('settings.about.source') }}
          </a>
          <pre v-for="i in p.texts" :key="i" class="licence-text">{{ list!.texts[i] }}</pre>
        </template>
      </details>
    </section>
  </div>
</template>
