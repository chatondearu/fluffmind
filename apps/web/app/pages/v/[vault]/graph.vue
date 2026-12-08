<script setup lang="ts">
import type { GraphData } from '../../../utils/vault-types'
import { useI18n } from 'vue-i18n'

// The vault's graph (moved from `/graph`; UI-6 redesigns it). One page per vault.
definePageMeta({ key: route => String(route.params.vault) })

const { t } = useI18n()
const route = useRoute()
const vault = computed(() => String(route.params.vault))
watch(vault, v => rememberVaultId(v), { immediate: true })
// Page state (the page is mounted per vault), not useFetch: see NotePane.
const data = ref<GraphData | null>(null)
$fetch<GraphData>(vaultApi(vault.value, 'graph')).then((g) => {
  data.value = g
}, () => {})
useViewTitle(() => t('graph.title'))
</script>

<template>
  <section class="pane" :aria-label="t('graph.title')">
    <ShellPage wide>
      <h1 class="page-title">
        {{ t('graph.title') }}
      </h1>
      <p class="caption">
        {{ t('graph.hint') }}
      </p>
      <GraphView v-if="data" :nodes="data.nodes" :edges="data.edges" @select-node="id => navigateTo(notePath(vault, id))" />
    </ShellPage>
  </section>
</template>
