<script setup lang="ts">
import { FluffmindButton, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import type { ImportReport } from '../../utils/transfer'
import { entryReason, exportUrl, importUrl, transferRefusal } from '../../utils/transfer'

// Settings → Vault → Export and import (card android-3): one vault of this instance as a zip.
// A reader exports, a writer imports too; a remote server's vault has neither.
const props = defineProps<{ vault: string, name: string, canImport: boolean }>()

const { t } = useI18n()
const toast = useToast()

const exporting = ref(false)
const importing = ref(false)
const picker = ref<HTMLInputElement | null>(null)
const report = ref<ImportReport | null>(null)

const groups = computed(() => {
  const done = report.value
  if (!done) return []
  return [
    { key: 'added', lines: done.added },
    { key: 'renamed', lines: done.renamed.map(r => t('settings.vault.transfer.savedAs', { path: r.path, savedAs: r.savedAs })) },
    { key: 'identical', lines: done.identical },
    { key: 'refused', lines: done.refused.map(r => `${r.path} — ${t(entryReason(r.reason))}`) },
  ]
})

function refused(error: unknown, direction: 'export' | 'import') {
  const { key, detail } = transferRefusal(error, direction)
  toast.show(t(key, { detail }), 'error')
}

async function exportVault() {
  if (exporting.value) return
  exporting.value = true
  try {
    // Asked first: a refusal would otherwise be saved as the file.
    await $fetch(exportUrl(props.vault), { query: { check: 1 } })
    // Not in the document: the desktop window's link script must not take this click to the
    // browser, which has no session of a locked app.
    const link = document.createElement('a')
    link.href = exportUrl(props.vault)
    link.download = ''
    link.click()
  }
  catch (error) {
    refused(error, 'export')
  }
  finally {
    exporting.value = false
  }
}

async function importZip(event: Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  // The same file can be picked again.
  input.value = ''
  if (!file) return
  importing.value = true
  report.value = null
  try {
    report.value = await $fetch<ImportReport>(importUrl(props.vault), {
      method: 'POST',
      body: file,
      headers: { 'Content-Type': 'application/octet-stream' },
    })
  }
  catch (error) {
    refused(error, 'import')
  }
  finally {
    importing.value = false
  }
}
</script>

<template>
  <h2>{{ t('settings.vault.transfer.title') }}</h2>
  <div class="setting">
    <div>
      <div class="setting-title">
        {{ t('settings.vault.transfer.exportTitle', { name }) }}
      </div>
      <p class="help">
        {{ t('settings.vault.transfer.exportHelp') }}
      </p>
    </div>
    <FluffmindButton variant="secondary" :disabled="exporting" @click="exportVault">
      <span class="i-lucide-download" aria-hidden="true" />
      {{ t('settings.vault.transfer.export') }}
    </FluffmindButton>
  </div>
  <div v-if="canImport" class="setting">
    <div>
      <div class="setting-title">
        {{ t('settings.vault.transfer.importTitle', { name }) }}
      </div>
      <p class="help">
        {{ t('settings.vault.transfer.importHelp') }}
      </p>
    </div>
    <FluffmindButton variant="secondary" :disabled="importing" @click="picker?.click()">
      <span class="i-lucide-upload" aria-hidden="true" />
      {{ t(importing ? 'settings.vault.transfer.importing' : 'settings.vault.transfer.import') }}
    </FluffmindButton>
    <input ref="picker" type="file" accept=".zip,application/zip" hidden data-testid="import-file" @change="importZip">
  </div>
  <!-- Said as a whole: the counts, then each group's files on demand. -->
  <div role="status" class="transfer-report">
    <template v-if="report">
      <p class="setting-title">
        {{ t('settings.vault.transfer.done', { name }) }}
      </p>
      <template v-for="group in groups" :key="group.key">
        <details v-if="group.lines.length" :data-testid="`import-${group.key}`" :open="group.key === 'renamed' || group.key === 'refused'">
          <summary>{{ t(`settings.vault.transfer.${group.key}`, { n: group.lines.length }) }}</summary>
          <ul>
            <li v-for="line in group.lines" :key="line">
              {{ line }}
            </li>
          </ul>
        </details>
      </template>
      <p v-if="groups.every(group => !group.lines.length)" class="help">
        {{ t('settings.vault.transfer.nothing') }}
      </p>
    </template>
  </div>
</template>
