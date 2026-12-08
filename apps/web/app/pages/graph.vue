<script setup lang="ts">
// Old graph URL: each vault has its own, `/v/<vault>/graph` (UI-3).
const vault = useVaultId()
await navigateTo(`/v/${encodeURIComponent(vault.value)}/graph`, { replace: true })
</script>

<template>
  <div />
</template>
