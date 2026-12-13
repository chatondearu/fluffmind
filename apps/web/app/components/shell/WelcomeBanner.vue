<script setup lang="ts">
import { FluffmindButton, FluffmindIconButton } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { loadVaults } from '../../composables/useVaults'
import { welcomeFolder } from '../../utils/onboarding'

// The welcome banner on a vault home (PRD-044 decision 9, owner 2026-12-13): where the notes
// live, with Rename (Settings → Vault) and Add vault (the onboarding). Dismissed per browser.
// Not in the prototype: app-only `e2e/parity/welcome.spec.ts`.
const props = defineProps<{ vault: string }>()
const { t } = useI18n()
const { vaults, canAddVault } = useVaults()

const KEY = 'fluffmind-welcome-dismissed'
function dismissedHere(): boolean {
  try {
    return localStorage.getItem(KEY) === '1'
  }
  catch {
    return false
  }
}

const folder = ref<string | null>(null)
const name = computed(() => vaults.value.find(v => v.id === props.vault)?.name ?? props.vault)

onMounted(async () => {
  await loadVaults()
  if (!canAddVault.value || dismissedHere()) return
  const entries = (await $fetch<{ vaults: { id: string, path: string }[] }>('/api/admin/vaults').catch(() => null))?.vaults ?? null
  folder.value = welcomeFolder({ canAddVault: canAddVault.value, dismissed: dismissedHere(), vault: props.vault, entries })
})

function dismiss() {
  folder.value = null
  try {
    localStorage.setItem(KEY, '1')
  }
  catch {
    // Private mode or full storage: hidden until the page reloads.
  }
  // The banner held the focus: give it to the page, not the document body.
  document.getElementById('main')?.focus()
}
</script>

<template>
  <section v-if="folder" class="welcome" aria-labelledby="welcome-title" data-testid="welcome-banner" @keydown.esc="dismiss">
    <div class="welcome-head">
      <span class="i-lucide-sparkles icon" aria-hidden="true" />
      <h2 id="welcome-title" class="title">
        {{ t('shell.welcome.title', { name }) }}
      </h2>
      <FluffmindIconButton class="close" :label="t('common.dismiss')" @click="dismiss">
        <span class="i-lucide-x icon" aria-hidden="true" />
      </FluffmindIconButton>
    </div>
    <p class="body">
      {{ t('shell.welcome.body') }}
    </p>
    <code class="path">{{ folder }}</code>
    <div class="actions">
      <FluffmindButton variant="secondary" as-child>
        <NuxtLink to="/settings/vault">
          {{ t('shell.welcome.rename') }}
        </NuxtLink>
      </FluffmindButton>
      <FluffmindButton variant="secondary" as-child>
        <NuxtLink to="/onboarding">
          {{ t('shell.welcome.addVault') }}
        </NuxtLink>
      </FluffmindButton>
    </div>
  </section>
</template>

<style scoped>
/* DESIGN.md `welcome-banner`. */
.welcome { display: grid; gap: var(--fm-space-xs); padding: var(--fm-space-md); margin-bottom: var(--fm-space-xl); border: 0.0625rem solid var(--fm-hairline); border-radius: var(--fm-radius-lg); background: var(--fm-surface); color: var(--fm-ink); text-align: left; }
.welcome-head { display: flex; align-items: center; gap: var(--fm-space-xs); }
.title { flex: 1; min-width: 0; margin: 0; font-size: var(--fm-text-ui); font-weight: 600; }
.icon { width: 1rem; height: 1rem; flex: none; }
.welcome-head > .icon { color: var(--fm-primary); }
.body { margin: 0; font-size: var(--fm-text-ui); color: var(--fm-slate); }
.path { font-family: var(--fm-font-mono); font-size: var(--fm-text-caption); color: var(--fm-charcoal); overflow-wrap: anywhere; }
.actions { display: flex; flex-wrap: wrap; gap: var(--fm-space-xs); margin-top: var(--fm-space-xxs); }
@media (max-width: 47.99rem) {
  .actions { flex-direction: column; }
  .actions :deep(a), .close { min-height: 2.75rem; }
  .close { min-width: 2.75rem; }
}
</style>
