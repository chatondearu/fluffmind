<script setup lang="ts">
// Old board URL: a board is a note, shown as a board on its note URL (UI-3).
const route = useRoute()
const vault = useVaultId()
const slug = route.params.slug
const id = Array.isArray(slug) ? slug.join('/') : String(slug)

await loadVaults()
await navigateTo(vault.value ? notePath(vault.value, id) : '/', { replace: true })
</script>

<template>
  <div />
</template>
