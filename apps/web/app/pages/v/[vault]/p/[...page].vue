<script setup lang="ts">
// A vault HTML page, `/v/<vault>/p/<path>` (ADR-033). The route param is `page`, so the shell
// takes it neither for a note nor for an attachment. One page per file.
definePageMeta({ key: route => route.path })

const route = useRoute()
const vault = computed(() => String(route.params.vault))
const path = computed(() => {
  const p = route.params.page
  return Array.isArray(p) ? p.join('/') : String(p)
})
watch(vault, v => rememberVaultId(v), { immediate: true })
</script>

<template>
  <ShellHtmlPage :vault="vault" :path="path" />
</template>
