<script setup lang="ts">
import { useI18n } from 'vue-i18n'

import { PHONE_HIDDEN_SECTIONS } from '../utils/platform'

// Settings (PRD-044 UI-9, prototype `#/settings/*`, Obsidian layout): the section list and
// one content container for every section (`settings-content-width`). Below 768px the list
// is a strip at the bottom, rendered after the pane so the focus order follows what you see.
const { t } = useI18n()
const route = useRoute()
const mobile = useMobile()
const { sections, session, android } = await useSettings()
useViewTitle(() => t('settings.title'))

const current = computed(() => route.path.split('/')[2] ?? '')
// A section the phone does not have, or the phone's own elsewhere, opened by its URL.
watch([current, session], () => {
  const absent = android.value ? PHONE_HIDDEN_SECTIONS.includes(current.value) : !!session.value && current.value === 'about'
  if (absent) void navigateTo('/settings/appearance', { replace: true })
}, { immediate: true })
</script>

<template>
  <div class="settings">
    <nav v-if="!mobile" class="settings-nav" :aria-label="t('settings.sections')">
      <NuxtLink v-for="s in sections" :key="s.id" :to="`/settings/${s.id}`" class="sb-row" :aria-current="current === s.id ? 'page' : undefined">
        <span class="icon" :class="s.icon" aria-hidden="true" />
        <span class="grow">{{ s.label }}</span>
      </NuxtLink>
    </nav>
    <div class="settings-pane">
      <div class="settings-content" data-testid="settings-content">
        <NuxtPage />
      </div>
    </div>
    <nav v-if="mobile" class="settings-nav" :aria-label="t('settings.sections')">
      <NuxtLink v-for="s in sections" :key="s.id" :to="`/settings/${s.id}`" class="sb-row" :aria-current="current === s.id ? 'page' : undefined">
        <span class="icon" :class="s.icon" aria-hidden="true" />
        <span class="grow">{{ s.label }}</span>
      </NuxtLink>
    </nav>
  </div>
</template>
