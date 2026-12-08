<script setup lang="ts">
import { lastVault } from '../composables/useShell'
import type { VaultInfo } from '../composables/useVaults'

// `/` opens the last vault this browser used (else the first one) at its last note.
const { data } = await useFetch<VaultInfo[]>('/api/vaults', { key: 'vaults' })
const ids = (data.value ?? []).map(v => v.id)
const last = lastVault()
// The Node server has no vault list: its one vault is `default`.
const vault = last && ids.includes(last) ? last : ids[0] ?? 'default'
await navigateTo(`/v/${encodeURIComponent(vault)}`, { replace: true })
</script>

<template>
  <div />
</template>
