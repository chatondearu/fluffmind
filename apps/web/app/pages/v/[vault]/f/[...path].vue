<script setup lang="ts">
// An attachment shown in the content view, `/v/<vault>/f/<path>` (card media-5): the media
// viewer (`ShellMediaPane`, also the split's right pane, media-6). The route param is `path`,
// not `slug`, so the shell never takes it for a note (`useShell` `currentNote`).
// One page per file: a rename or move replaces the URL and mounts it afresh.
definePageMeta({ key: route => route.path })

const route = useRoute()
const vault = computed(() => String(route.params.vault))
const path = computed(() => {
  const p = route.params.path
  return Array.isArray(p) ? p.join('/') : String(p)
})
watch(vault, v => rememberVaultId(v), { immediate: true })
</script>

<template>
  <ShellMediaPane :vault="vault" :path="path" :pane="0" />
</template>
