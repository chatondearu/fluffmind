<script setup lang="ts">
import { FluffmindButton } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { lastNote } from '../../../composables/useShell'
import { defaultNoteId } from '../../../utils/shell'

// A vault's home: its last note (per vault, this browser), else its index, else an empty
// state; a list that could not be loaded says so (it is not an empty vault).
const { t } = useI18n()
const route = useRoute()
const vault = String(route.params.vault)
rememberVaultId(vault)
const { readOnly } = useVaults()
const { createNote } = useShell()

const { data, ready, error, unavailable, refresh } = useVaultNotes(vault)
useViewTitle(() => error.value ? t('shell.loadFailed.title') : t('shell.emptyVault.title'))

async function open() {
  const id = defaultNoteId((data.value?.notes ?? []).map(n => n.id), lastNote(vault))
  if (id) await navigateTo(notePath(vault, id), { replace: true })
}
await ready
await open()

async function retry() {
  await refresh()
  await open()
}
</script>

<template>
  <section class="pane" :aria-label="error ? t('shell.loadFailed.title') : t('shell.emptyVault.title')">
    <ShellPage>
      <ShellRemoteUnavailable v-if="error && unavailable" :failure="unavailable" @retry="retry" />
      <div v-else-if="error" class="empty" data-testid="empty-state">
        <span class="i-lucide-cloud-off icon" aria-hidden="true" />
        <h2>{{ t('shell.loadFailed.title') }}</h2>
        <p>{{ t('shell.loadFailed.body') }}</p>
        <FluffmindButton size="lg" @click="retry">
          {{ t('shell.loadFailed.retry') }}
        </FluffmindButton>
      </div>
      <ShellMenuEntryBanner v-if="!error" />
      <ShellWelcomeBanner v-if="!error" :vault="vault" />
      <div v-if="!error" class="empty" data-testid="empty-state">
        <span class="i-lucide-folder-open icon" aria-hidden="true" />
        <h2>{{ t('shell.emptyVault.title') }}</h2>
        <p>{{ t('shell.emptyVault.body') }}</p>
        <FluffmindButton v-if="!readOnly" size="lg" @click="createNote(vault, 'index', `# ${t('shell.emptyVault.firstNote')}\n\n`)">
          {{ t('tree.newNote') }}
        </FluffmindButton>
      </div>
    </ShellPage>
  </section>
</template>
