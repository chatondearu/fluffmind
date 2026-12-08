<script setup lang="ts">
// Old note URL: notes now live under /v/<vault>/n/<note> (PRD-043, UI-1).
const route = useRoute()
const vault = useVaultId()
const slug = route.params.slug
const id = Array.isArray(slug) ? slug.join('/') : String(slug)

await loadVaults()
await navigateTo(vault.value ? { path: notePath(vault.value, id), query: route.query, hash: route.hash } : '/', { replace: true })
</script>

<template>
  <div />
</template>
