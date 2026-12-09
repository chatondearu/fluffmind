<script setup lang="ts">
import type { GraphData } from '../../../utils/vault-types'
import { useI18n } from 'vue-i18n'

import { remoteFailure, type RemoteFailure } from '../../../utils/remotes'

// The vault's graph (PRD-044 UI-6). One page per vault.
definePageMeta({ key: route => String(route.params.vault) })

const { t } = useI18n()
const route = useRoute()
const vault = computed(() => String(route.params.vault))
watch(vault, v => rememberVaultId(v), { immediate: true })
// Page state (the page is mounted per vault), not useFetch: see NotePane.
const data = ref<GraphData | null>(null)
const unavailable = ref<RemoteFailure | null>(null)
function load() {
  $fetch<GraphData>(vaultApi(vault.value, 'graph')).then((g) => {
    data.value = g
    unavailable.value = null
  }, (error) => {
    unavailable.value = remoteFailure(error)
  })
}
load()
useViewTitle(() => t('graph.title'))
</script>

<template>
  <section class="pane" :aria-label="t('graph.title')">
    <!-- The prototype shows no title on the graph; the page still has its h1. -->
    <h1 class="sr-only">
      {{ t('graph.title') }}
    </h1>
    <GraphView v-if="data" :vault="vault" :data="data" />
    <ShellPage v-else-if="unavailable">
      <ShellRemoteUnavailable :failure="unavailable" @retry="load" />
    </ShellPage>
  </section>
</template>
