<script setup lang="ts">
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
const { public: { authEnabled } } = useRuntimeConfig()
</script>

<template>
  <main class="md3-page max-w-3xl">
    <h1 class="md3-display-sm">
      {{ t('home.welcome') }}
    </h1>
    <i18n-t keypath="home.intro" tag="p" class="mt-2 md3-body-md text-on-surface-variant">
      <template #plus>
        <strong>+</strong>
      </template>
    </i18n-t>
    <i18n-t v-if="authEnabled" keypath="home.linkRepo" tag="p" class="mt-4 md3-body-md text-on-surface-variant">
      <template #settings>
        <NuxtLink to="/settings/workspace" class="text-primary hover:underline">
          {{ t('home.workspaceSettings') }}
        </NuxtLink>
      </template>
    </i18n-t>
  </main>
</template>
