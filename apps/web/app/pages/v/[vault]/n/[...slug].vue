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
    <!-- The right pane: a note, or an attachment in the media viewer (card media-6). -->
    <template v-if="split">
      <ShellMediaPane v-if="state.splitKind === 'file'" :key="`split-file:${vault}:${split}`" :vault="vault" :path="split" :pane="1" />
      <ShellNotePane v-else :id="split" :key="`split:${vault}:${split}`" :vault="vault" :pane="1" />
    </template>
  </div>
</template>
