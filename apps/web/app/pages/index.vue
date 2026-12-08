<script setup lang="ts">
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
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
  </main>
</template>
