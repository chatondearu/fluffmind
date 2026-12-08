<script setup lang="ts">
// A note of a vault, `/v/<vault>/n/<note>` (PRD-043), and the note open on the right (split).
// One page per vault: each pane is keyed by its note, so a note's editor never outlives it.
definePageMeta({
  key: route => String(route.params.vault),
})

const route = useRoute()
const { state } = useShell()
const vault = computed(() => String(route.params.vault))
const id = computed(() => {
  const slug = route.params.slug
  return Array.isArray(slug) ? slug.join('/') : String(slug)
})
watch(vault, v => rememberVaultId(v), { immediate: true })
const split = computed(() => state.value.splitVault === vault.value ? state.value.split : null)
</script>

<template>
  <div class="panes">
    <ShellNotePane :id="id" :key="`${vault}:${id}`" :vault="vault" :pane="0" />
    <ShellNotePane v-if="split" :id="split" :key="`split:${vault}:${split}`" :vault="vault" :pane="1" />
  </div>
</template>
