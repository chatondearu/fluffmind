<script setup lang="ts">
import { lastVault } from '../composables/useShell'
import { vaultIds } from '../composables/useVaults'

// `/` opens the last vault this browser used (else the first one) at its last note; with
// no vault yet, the onboarding (UI-8).
const ids = await vaultIds()
const last = lastVault()
const vault = last && ids.includes(last) ? last : ids[0]
await navigateTo(vault ? `/v/${encodeURIComponent(vault)}` : '/onboarding', { replace: true })
</script>

<template>
  <div />
</template>
