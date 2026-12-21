<script setup lang="ts">
import { FluffmindTextField, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { customDays, RETENTION_DAYS } from '../../utils/history'

// Settings → Vault → History (card history-4, ADR-036 § 8): how long the vault's versions and
// deleted items are kept, set by its owners (never relayed to a remote vault).
const props = defineProps<{ vault: string, editable: boolean }>()

const { t } = useI18n()
const toast = useToast()
const url = `/api/vaults/${encodeURIComponent(props.vault)}/history/settings`

const saved = ref<number | null>(null)
const choice = ref('')
const custom = ref('')
const invalid = ref(false)

function show(days: number) {
  saved.value = days
  const preset = (RETENTION_DAYS as readonly number[]).includes(days)
  choice.value = preset ? String(days) : 'custom'
  custom.value = preset ? '' : String(days)
  invalid.value = false
}
void $fetch<{ days: number }>(url).then(res => show(res.days), () => {})

async function save(days: number) {
  try {
    show((await $fetch<{ days: number }>(url, { method: 'PUT', body: { days } })).days)
    toast.show(t('settings.vault.saved'))
  }
  catch (error) {
    toast.show((error as { data?: { error?: string } }).data?.error ?? t('settings.saveFailed'), 'error')
    if (saved.value !== null) show(saved.value)
  }
}

function pick() {
  if (choice.value !== 'custom') void save(Number(choice.value))
}
function saveCustom() {
  const days = customDays(custom.value)
  invalid.value = days === null
  if (days !== null) void save(days)
}
</script>

<template>
  <template v-if="saved !== null">
    <h2>{{ t('settings.vault.history.title') }}</h2>
    <div class="field">
      <label for="history-retention">{{ t('settings.vault.history.keep') }}</label>
      <select id="history-retention" v-model="choice" class="settings-select" :disabled="!editable" aria-describedby="history-retention-help" @change="pick">
        <option v-for="days in RETENTION_DAYS" :key="days" :value="String(days)">
          {{ days ? t('settings.vault.history.days', { n: days }) : t('settings.vault.history.unlimited') }}
        </option>
        <option value="custom">
          {{ t('settings.vault.history.custom') }}
        </option>
      </select>
      <p id="history-retention-help" class="help">
        {{ t('settings.vault.history.help') }}
      </p>
    </div>
    <div v-if="choice === 'custom'" class="field">
      <FluffmindTextField
        v-model="custom"
        type="number"
        inputmode="numeric"
        :label="t('settings.vault.history.customLabel')"
        :error="invalid ? t('settings.vault.history.invalid') : ''"
        :disabled="!editable"
        @change="saveCustom"
      />
    </div>
  </template>
</template>
