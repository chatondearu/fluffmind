<script setup lang="ts">
import { lastVault } from '../composables/useShell'
import { vaultIds } from '../composables/useVaults'

// `/` opens the last vault this browser used (else the first one) at its last note.
const ids = await vaultIds()
const last = lastVault()
const vault = last && ids.includes(last) ? last : ids[0] ?? 'default'
await navigateTo(`/v/${encodeURIComponent(vault)}`, { replace: true })
</script>

<template>
  <div />
</template>
