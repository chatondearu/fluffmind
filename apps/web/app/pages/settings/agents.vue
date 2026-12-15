<script setup lang="ts">
import type { AgentService, CliPath } from '../../utils/settings'
import { FluffmindButton, FluffmindCheckbox, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'
import { cliHelp, cliRefusal, serviceHelp, serviceSettled } from '../../utils/settings'

// Settings → Agents, app-wide (PRD-052 § 5, owner D4; card A4): every local vault the user owns,
// each with its agent-access switch (off by default, ADR-010 `agent_vault`) and, once on, its
// MCP endpoint and tokens (`SettingsAgentTokens`). On a desktop the switch also connects the
// fluffmind command line (`desktop`: the binary issues `cli@<host>` and stores it), and the
// agent service switch (card A5) keeps Fluffmind serving agents with the window closed. A remote
// server's vault (`server` set, card A10) is relayed with this app's sign-in to that server.
const { t } = useI18n()
const toast = useToast()

interface Row { id: string, name: string, agentEnabled: boolean, version: number, server?: { name: string } }
const list = await $fetch<{ desktop: boolean, vaults: Omit<Row, 'version'>[] }>('/api/agent/vaults').catch(() => null)
const desktop = list?.desktop ?? false
const rows = ref<Row[]>(list?.vaults.map(v => ({ ...v, version: 0 })) ?? [])

// An unknown route (404) where the binary offers no agent service: the switch is not shown.
const statusApi = '/api/system/agent-service'
const service = ref<AgentService | null>(desktop ? await $fetch<AgentService>(statusApi).catch(() => null) : null)
const switching = ref(false)
const serviceText = computed(() => {
  if (!service.value) return ''
  if (switching.value) return t('settings.agents.service.switching')
  return t(`settings.agents.service.${serviceHelp(service.value)}`, { binary: service.value.binary ?? '' })
})

// The fluffmind command on PATH (card A8): a desktop's too (404 elsewhere: hidden).
const cliApi = '/api/system/cli-path'
const cli = ref<CliPath | null>(desktop ? await $fetch<CliPath>(cliApi).catch(() => null) : null)
const installing = ref(false)

/** Install (POST) or Remove (DELETE); a refusal (409 `reason`) is worded, then the status read again. */
async function changeCli(method: 'POST' | 'DELETE') {
  installing.value = true
  try {
    cli.value = await $fetch<CliPath>(cliApi, { method, body: {} })
  }
  catch (error) {
    const reason = (error as { data?: { reason?: string } }).data?.reason
    toast.show(t(cliRefusal(reason) ?? 'settings.saveFailed'), 'error')
    cli.value = await $fetch<CliPath>(cliApi).catch(() => cli.value)
  }
  installing.value = false
}

async function setService(on: boolean) {
  // On hands the vaults to the service; off from the service hands them back to this app.
  const handover = on || service.value?.state === 'running'
  switching.value = true
  try {
    service.value = await $fetch<AgentService>(statusApi, { method: 'PUT', body: { on } })
  }
  catch (error) {
    // 409 `running`: another Fluffmind already serves this address (it would only fail there).
    const running = (error as { data?: { reason?: string } }).data?.reason === 'running'
    toast.show(t(running ? 'settings.agents.service.taken' : 'settings.saveFailed'), 'error')
    service.value = await $fetch<AgentService>(statusApi).catch(() => service.value)
    switching.value = false
    return
  }
  if (!handover) {
    switching.value = false
    return
  }
  // The server that answered stops; ask until the other one does, then reload so the live
  // updates reconnect to it.
  for (let i = 0; i < 60; i++) {
    await new Promise(resolve => setTimeout(resolve, 1000))
    const now = await $fetch<AgentService>(statusApi).catch(() => null)
    const settled = serviceSettled(on, now)
    if (settled === 'done') {
      window.location.reload()
      return
    }
    if (settled === 'failed') {
      // The app took the vaults back: off also clears the command line's service mark.
      service.value = await $fetch<AgentService>(statusApi, { method: 'PUT', body: { on: false } }).catch(() => now)
      toast.show(t('settings.agents.service.failed'), 'error')
      break
    }
  }
  switching.value = false
}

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
    <section v-if="service" :aria-label="t('settings.agents.service.title')">
      <div class="setting">
        <FluffmindCheckbox
          :model-value="service.on"
          :disabled="switching || service.managedBy === 'homebrew'"
          :label="t('settings.agents.service.label')"
          :help="serviceText"
          @update:model-value="setService($event)"
        />
      </div>
      <p class="sr-only" role="status">
        <template v-if="switching">
          {{ t('settings.agents.service.switching') }}
        </template>
      </p>
    </section>
    <section v-if="cli" :aria-label="t('settings.agents.cli.title')">
      <div class="setting">
        <div>
          <div class="setting-title">
            {{ t('settings.agents.cli.title') }}
          </div>
          <p class="help" role="status">
            {{ t(`settings.agents.cli.${cliHelp(cli)}`, { path: cli.path }) }}
          </p>
          <div v-if="cli.lines && !cli.taken" class="help">
            {{ t('settings.agents.cli.addLine') }}
            <p v-for="l in cli.lines" :key="l.shell" class="cli-line">
              <span class="cli-shell">{{ l.shell }}</span>
              <code>{{ l.line }}</code>
            </p>
          </div>
        </div>
        <FluffmindButton v-if="!cli.installed" variant="secondary" :disabled="installing || cli.taken" @click="changeCli('POST')">
          {{ t('settings.agents.cli.install') }}
        </FluffmindButton>
        <FluffmindButton v-else-if="cli.removable" variant="secondary" :disabled="installing" @click="changeCli('DELETE')">
          {{ t('settings.agents.cli.remove') }}
        </FluffmindButton>
      </div>
    </section>
    <p v-if="!list" class="help settings-notice">
      {{ t('settings.loadFailed') }}
    </p>
    <p v-else-if="!rows.length" class="help settings-notice">
      {{ t('settings.agents.noVaults') }}
    </p>
    <section v-for="row in rows" :key="row.id" :aria-label="row.name">
      <div class="setting">
        <FluffmindCheckbox
          v-if="row.server"
          :model-value="row.agentEnabled"
          :label="t('settings.agents.enableRemote', { name: row.name, server: row.server.name })"
          :help="t(row.agentEnabled ? 'settings.agents.remoteOnHelp' : 'settings.agents.remoteHelp', { server: row.server.name })"
          @update:model-value="setAccess(row, $event)"
        />
        <FluffmindCheckbox
          v-else
          :model-value="row.agentEnabled"
          :label="t('settings.agents.enable', { name: row.name })"
          :help="row.agentEnabled ? t('settings.agents.onHelp') : t('settings.agents.enableHelp')"
          @update:model-value="setAccess(row, $event)"
        />
      </div>
      <SettingsAgentTokens v-if="row.agentEnabled" class="agent-tokens" :vault="row.id" :name="row.name" :version="row.version" :remote="!!row.server" />
    </section>
  </div>
</template>
