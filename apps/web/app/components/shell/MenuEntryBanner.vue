<script setup lang="ts">
import { FluffmindButton } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { loadVaults } from '../../composables/useVaults'

// The AppImage's offer to add itself to the app menu (ADR-027 § 5): asked on a vault home
// until answered; the binary remembers a no. `session.menuEntry` is set by the AppImage only.
const { t } = useI18n()
const { session } = useVaults()

const api = '/api/system/menu-entry'
const offer = ref(false)
const failed = ref(false)

onMounted(async () => {
  await loadVaults()
  if (!session.value?.menuEntry) return
  offer.value = (await $fetch<{ offer: boolean }>(api).catch(() => null))?.offer ?? false
})

async function answer(method: 'POST' | 'DELETE') {
  failed.value = false
  try {
    offer.value = (await $fetch<{ offer: boolean }>(api, { method, body: {} })).offer
    // The banner held the focus: give it to the page, not the document body.
    if (!offer.value) document.getElementById('main')?.focus()
  }
  catch {
    failed.value = true
  }
}
</script>

<template>
  <section v-if="offer" class="menu-entry" aria-labelledby="menu-entry-title" data-testid="menu-entry-banner">
    <h2 id="menu-entry-title" class="title">
      {{ t('shell.menuEntry.title') }}
    </h2>
    <p class="body">
      {{ t('shell.menuEntry.body') }}
    </p>
    <p v-if="failed" class="body" role="alert">
      {{ t('shell.menuEntry.failed') }}
    </p>
    <div class="actions">
      <FluffmindButton @click="answer('POST')">
        {{ t('shell.menuEntry.add') }}
      </FluffmindButton>
      <FluffmindButton variant="secondary" @click="answer('DELETE')">
        {{ t('shell.menuEntry.no') }}
      </FluffmindButton>
    </div>
  </section>
</template>

<style scoped>
/* DESIGN.md `menu-entry-banner`. */
.menu-entry { display: grid; gap: var(--fm-space-xs); padding: var(--fm-space-md); margin-bottom: var(--fm-space-xl); border: 0.0625rem solid var(--fm-hairline); border-radius: var(--fm-radius-lg); background: var(--fm-surface); color: var(--fm-ink); text-align: left; }
.title { margin: 0; font-size: var(--fm-text-ui); font-weight: 600; }
.body { margin: 0; font-size: var(--fm-text-ui); color: var(--fm-slate); }
.actions { display: flex; flex-wrap: wrap; gap: var(--fm-space-xs); margin-top: var(--fm-space-xxs); }
@media (max-width: 47.99rem) {
  .actions { flex-direction: column; }
  .actions :deep(button) { min-height: 2.75rem; }
}
</style>
