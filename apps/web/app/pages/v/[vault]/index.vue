<script setup lang="ts">
import { FluffmindButton } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { lastNote } from '../../../composables/useShell'
import { defaultNoteId } from '../../../utils/shell'

// A vault's home: its last note (per vault, this browser), else its index, else an empty state.
const { t } = useI18n()
const route = useRoute()
const vault = String(route.params.vault)
rememberVaultId(vault)
const { readOnly } = useVaults()
const { createNote } = useShell()
useViewTitle(() => t('shell.emptyVault.title'))

const { data, ready } = useVaultNotes(vault)
await ready
const id = defaultNoteId((data.value?.notes ?? []).map(n => n.id), lastNote(vault))
if (id) await navigateTo(notePath(vault, id), { replace: true })
</script>

<template>
  <section class="pane" :aria-label="t('shell.emptyVault.title')">
    <ShellPage>
      <div class="empty" data-testid="empty-state">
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
