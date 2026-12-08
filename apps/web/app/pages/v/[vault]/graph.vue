<script setup lang="ts">
import type { GraphData } from '../../../utils/vault-types'
import { useI18n } from 'vue-i18n'

// The vault's graph (moved from `/graph`; UI-6 redesigns it). One page per vault.
definePageMeta({ key: route => String(route.params.vault) })

const { t } = useI18n()
const route = useRoute()
const vault = computed(() => String(route.params.vault))
watch(vault, v => rememberVaultId(v), { immediate: true })
const { data } = useFetch<GraphData>(() => vaultApi(vault.value, 'graph'))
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
