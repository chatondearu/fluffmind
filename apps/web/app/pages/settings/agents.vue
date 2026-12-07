<script setup lang="ts">
import { FluffmindCard } from '@fluffmind/design-system/src/components'
import WorkspaceAgentSection from '../../components/settings/WorkspaceAgentSection.vue'

// Agent tokens per vault on the Rust core (PLAN-043 R6). The redesigned Agents section
// replaces this page in UI-9.
interface VaultRow {
  id: string
  role: 'read' | 'write' | 'owner'
}

const { data: vaults, error } = await useFetch<VaultRow[]>('/api/vaults')
const owned = computed(() => (vaults.value ?? []).filter(vault => vault.role === 'owner'))
</script>

<template>
  <main class="md3-page">
    <header class="mb-8">
      <h1 class="md3-display-sm">
        Agents
      </h1>
      <p class="mt-1 md3-body-md text-on-surface-variant">
        Tokens MCP et CLI, par vault.
      </p>
    </header>

    <FluffmindCard v-if="error" padding="lg">
      <p class="md3-body-md text-error">
        Impossible de charger les vaults.
      </p>
    </FluffmindCard>
    <p v-else-if="owned.length === 0" class="md3-body-md text-on-surface-variant">
      Aucun vault dont vous êtes propriétaire.
    </p>

    <section v-for="vault in owned" :key="vault.id">
      <h2 class="mb-2 md3-title-md">
        {{ vault.id }}
      </h2>
      <WorkspaceAgentSection
        :workspace-id="vault.id"
        :api-base="`/api/vaults/${encodeURIComponent(vault.id)}/agent`"
      />
    </section>
  </main>
</template>
