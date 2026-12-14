<script setup lang="ts">
import { useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import type { ModuleInfo, ModulesRefusal } from '../../utils/modules'
import { vaultModules } from '../../utils/modules'

// Settings → Vault → Modules (ADR-031 § 1): the modules the server allows, switched on for this
// vault by its owners (`PUT /api/vaults/{vault}/modules/{id}`); others see them read-only.
// `refusal`: why an owner's switches are read-only: a `--vault` server (409, no fluffmind.toml to
// edit) or an open instance (403, every config edit refused).
const props = defineProps<{ vault: string, owner: boolean, refusal: ModulesRefusal }>()
const { t } = useI18n()
const toast = useToast()
// The intro says why the switches are read-only; each disabled switch points at it.
const introId = useId()

const all = ref<ModuleInfo[] | null>(null)
const modules = computed(() => vaultModules(all.value ?? [], props.vault))
const failed = ref(false)
onMounted(async () => {
  all.value = await $fetch<ModuleInfo[]>('/api/modules').catch(() => {
    failed.value = true
    return null
  })
})

async function toggle(module: ModuleInfo, enabled: boolean) {
  const name = t(`${module.i18nPrefix}.name`)
  try {
    const url = `/api/vaults/${encodeURIComponent(props.vault)}/modules/${encodeURIComponent(module.id)}`
    const next = await $fetch<ModuleInfo>(url, { method: 'PUT', body: { enabled } })
    all.value = (all.value ?? []).map(m => m.id === next.id ? next : m)
    toast.show(t(enabled ? 'settings.modules.turnedOn' : 'settings.modules.turnedOff', { name }))
  }
  catch (error) {
    toast.show((error as { data?: { error?: string } }).data?.error ?? t('settings.saveFailed'), 'error')
  }
}
</script>

<template>
  <div class="vault-modules">
    <p v-if="failed" class="help settings-notice">
      {{ t('settings.loadFailed') }}
    </p>
    <template v-else-if="modules.length">
      <p :id="introId" class="help settings-intro">
        {{ !owner ? t('settings.modules.ownerOnly') : refusal ? t(`settings.modules.${refusal}`) : t('settings.modules.vaultHelp') }}
      </p>
      <SettingsModuleRow
        v-for="m in modules"
        :key="m.id"
        :module="m"
        :on="m.vaults[vault] === true"
        :disabled="!owner || !!refusal"
        :describedby="!owner || refusal ? introId : undefined"
        @toggle="toggle(m, $event)"
      />
    </template>
    <!-- Under the tab's own heading: a short empty state, no second heading. -->
    <p v-else-if="all" class="help" data-testid="empty-state">
      {{ t('settings.modules.vaultEmpty') }}
    </p>
  </div>
</template>
