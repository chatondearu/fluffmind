<script setup lang="ts">
import { FluffmindCheckbox, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

// Settings → Agents, app-wide (PRD-052 § 5, owner D4; card A4): every local vault the user owns,
// each with its agent-access switch (off by default, ADR-010 `agent_vault`) and, once on, its
// MCP endpoint and tokens (`SettingsAgentTokens`). On a desktop the switch also connects the
// fluffmind command line (`desktop`: the binary issues `cli@<host>` and stores it).
const { t } = useI18n()
const toast = useToast()

interface Row { id: string, name: string, agentEnabled: boolean, version: number }
const list = await $fetch<{ desktop: boolean, vaults: Omit<Row, 'version'>[] }>('/api/agent/vaults').catch(() => null)
const desktop = list?.desktop ?? false
const rows = ref<Row[]>(list?.vaults.map(v => ({ ...v, version: 0 })) ?? [])

async function setAccess(row: Row, agentEnabled: boolean) {
  const api = `/api/vaults/${encodeURIComponent(row.id)}/agent`
  try {
    row.agentEnabled = (await $fetch<{ agentEnabled: boolean }>(api, { method: 'PATCH', body: { agentEnabled } })).agentEnabled
  }
  catch {
    toast.show(t('settings.saveFailed'), 'error')
    // A refused switch may still have changed the vault (a desktop one that could not connect
    // the command line turns it off again): show what the binary holds now.
    row.agentEnabled = (await $fetch<{ agentEnabled: boolean }>(api).catch(() => null))?.agentEnabled ?? row.agentEnabled
  }
  // The switch may have issued or revoked the desktop's token: the list shows it.
  row.version++
}
</script>

<template>
  <div>
    <h1>{{ t('settings.agents.title') }}</h1>
    <p class="help settings-intro">
      {{ t('settings.agents.intro') }}
    </p>
    <p v-if="desktop" class="help settings-intro">
      {{ t('settings.agents.desktop') }}
    </p>
    <p v-if="!list" class="help settings-notice">
      {{ t('settings.loadFailed') }}
    </p>
    <p v-else-if="!rows.length" class="help settings-notice">
      {{ t('settings.agents.noVaults') }}
    </p>
    <section v-for="row in rows" :key="row.id" :aria-label="row.name">
      <div class="setting">
        <FluffmindCheckbox
          :model-value="row.agentEnabled"
          :label="t('settings.agents.enable', { name: row.name })"
          :help="row.agentEnabled ? t('settings.agents.onHelp') : t('settings.agents.enableHelp')"
          @update:model-value="setAccess(row, $event)"
        />
      </div>
      <SettingsAgentTokens v-if="row.agentEnabled" class="agent-tokens" :vault="row.id" :name="row.name" :version="row.version" />
    </section>
  </div>
</template>
