<script setup lang="ts">
import { useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import type { ModuleInfo } from '../../utils/modules'
import { modulesRefusal } from '../../utils/modules'

// Settings → Modules (ADR-031 § 1): the built-in modules this server allows
// (`PUT /api/admin/modules/{id}`, admins and the solo owner). A new module is off until turned
// on here; each vault's owners then turn it on in Settings → Vault.
const { t } = useI18n()
const toast = useToast()
const { team, admin } = await useSettings()
const canEdit = computed(() => !team.value || admin.value)
const modules = ref<ModuleInfo[] | null>(await $fetch<ModuleInfo[]>('/api/modules').catch(() => null))
// Read-only where the switches would be refused (`modulesRefusal`: a `--vault` server, an open instance).
let failure: unknown
const listed = canEdit.value
  ? await $fetch<{ editable: boolean }>('/api/admin/vaults').catch((error) => {
      failure = error
      return null
    })
  : null
const refusal = canEdit.value ? modulesRefusal(listed, failure) : 'notEditable'
const editable = refusal === null

async function toggle(module: ModuleInfo, enabled: boolean) {
  const name = t(`${module.i18nPrefix}.name`)
  try {
    const next = await $fetch<ModuleInfo>(`/api/admin/modules/${encodeURIComponent(module.id)}`, { method: 'PUT', body: { enabled } })
    modules.value = (modules.value ?? []).map(m => m.id === next.id ? next : m)
    toast.show(t(enabled ? 'settings.modules.turnedOn' : 'settings.modules.turnedOff', { name }))
  }
  catch (error) {
    toast.show((error as { data?: { error?: string } }).data?.error ?? t('settings.saveFailed'), 'error')
  }
}
</script>

<template>
  <div>
    <h1>{{ t('settings.modules.title') }}</h1>
    <p v-if="!canEdit" class="help settings-notice">
      {{ t('settings.modules.adminOnly') }}
    </p>
    <p v-else-if="!modules" class="help settings-notice">
      {{ t('settings.loadFailed') }}
    </p>
    <template v-else-if="modules.length">
      <p id="modules-intro" class="help settings-intro">
        {{ refusal ? t(`settings.modules.${refusal}`) : t('settings.modules.instanceHelp') }}
      </p>
      <SettingsModuleRow
        v-for="m in modules"
        :key="m.id"
        :module="m"
        :on="m.instance"
        :disabled="!editable"
        :describedby="editable ? undefined : 'modules-intro'"
        @toggle="toggle(m, $event)"
      />
    </template>
    <div v-else class="empty" data-testid="empty-state">
      <span class="i-lucide-puzzle icon" aria-hidden="true" />
      <h2>{{ t('settings.modules.empty') }}</h2>
      <p>{{ t('settings.modules.emptyHelp') }}</p>
    </div>
  </div>
</template>
