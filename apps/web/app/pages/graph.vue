<script setup lang="ts">
// Old graph URL: each vault has its own, `/v/<vault>/graph` (UI-3).
const vault = useVaultId()
await loadVaults()
await navigateTo(vault.value ? `/v/${encodeURIComponent(vault.value)}/graph` : '/', { replace: true })
</script>

<template>
  <div />
</template>
