<script setup lang="ts">
import {
  FluffmindMenu,
  FluffmindMenuItem,
  FluffmindMenuLabel,
  FluffmindMenuSeparator,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { groupVaults, statusDot, statusKey } from '../../utils/remotes'

// Sidebar head: the vault button and its menu (PRD-044 § Vault switcher). One vault: no
// list, still Add vault (solo owner, team admin) and its settings. With remote servers
// (RS5): "This computer", then one group per server with its status.
const { t } = useI18n()
const { vaults, current, team, canAddVault, android } = useVaults()

const multi = computed(() => vaults.value.length > 1)
const groups = computed(() => groupVaults(vaults.value))
const remote = computed(() => groups.value.some(g => g.server))

/** Team mode or a remote vault: the access when it is less than owner (prototype vaultMenu). */
function hint(role: VaultRole) {
  if ((!team.value && !remote.value) || role === 'owner') return undefined
  return role === 'read' ? t('shell.vault.readOnly') : t('shell.vault.role.write')
}
</script>

<template>
  <FluffmindMenu :label="t('shell.vault.menu')">
    <template #trigger>
      <button type="button" class="vault-btn" :aria-label="t('shell.vault.button', { name: current.name })">
        <ShellVaultAvatar :vault="current" />
        <span class="grow">{{ current.name }}</span>
        <span class="i-lucide-chevron-down icon" aria-hidden="true" />
      </button>
    </template>
    <template v-if="multi">
      <template v-for="g in groups" :key="g.server?.id ?? ''">
        <FluffmindMenuLabel v-if="!g.server">
          {{ remote ? t(android ? 'phone.remotes.thisComputer' : 'remotes.thisComputer') : t('shell.vault.heading') }}
        </FluffmindMenuLabel>
        <FluffmindMenuLabel v-else>
          <span class="inline-flex items-center gap-2" data-testid="vault-group">
            {{ g.server.name }}<span class="dot" :class="statusDot(g.status)" aria-hidden="true" />{{ t(statusKey(g.status)) }}
          </span>
        </FluffmindMenuLabel>
        <FluffmindMenuItem
          v-for="v in g.vaults"
          :key="v.id"
          :hint="hint(v.role)"
          @select="navigateTo(`/v/${encodeURIComponent(v.id)}`)"
        >
          <span class="inline-flex items-center gap-2">
            <ShellVaultAvatar :vault="v" />{{ v.name }}<span v-if="v.id === current.id" class="i-lucide-check icon" /><span v-if="v.id === current.id" class="sr-only">✓</span>
          </span>
        </FluffmindMenuItem>
      </template>
      <FluffmindMenuSeparator />
    </template>
    <!-- Also with one vault: the only way to add a second one from the shell. -->
    <FluffmindMenuItem v-if="canAddVault" icon="i-lucide-plus" @select="navigateTo('/onboarding')">
      {{ t('shell.vault.add') }}
    </FluffmindMenuItem>
    <FluffmindMenuItem icon="i-lucide-settings-2" @select="navigateTo('/settings/vault')">
      {{ t('shell.vault.settings') }}
    </FluffmindMenuItem>
  </FluffmindMenu>
</template>
