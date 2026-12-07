<script setup lang="ts">
import type { GraphData } from '../../server/vault/index'
import { FluffmindButton } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
const { data } = await useFetch<GraphData>('/api/graph')
const router = useRouter()

function onSelectNode(id: string) {
  router.push(`/notes/${id}`)
}
</script>

<template>
  <main class="md3-page max-w-5xl">
    <header class="mb-6 flex flex-wrap items-end justify-between gap-4">
      <div>
        <h1 class="md3-display-sm">
          {{ t('graph.title') }}
        </h1>
        <p class="mt-1 md3-body-md text-on-surface-variant">
          {{ t('graph.subtitle') }}
        </p>
        <p class="mt-1 md3-label-md text-on-surface-variant">
          {{ t('graph.hint') }}
        </p>
      </div>
      <FluffmindButton variant="secondary" size="sm" as-child>
        <NuxtLink to="/">
          <span class="i-lucide-arrow-left" aria-hidden="true" /> {{ t('graph.notes') }}
        </NuxtLink>
      </FluffmindButton>
    </header>
    <GraphView v-if="data" :nodes="data.nodes" :edges="data.edges" @select-node="onSelectNode" />
  </main>
</template>
