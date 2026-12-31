<script setup lang="ts">
import { FluffmindCheckbox } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { useSpecialFolders } from '../../composables/useSpecialFolders'

// "Show special folders" (MR2, ADR-029): the file tree shows the `attachments/` folders and the
// templates folder, or hides them. Local to this browser and vault, so it is the same for a
// remote server's vault and for a `read` member (no vault write behind it).
const props = defineProps<{ vault: string }>()

const { t } = useI18n()
const show = useSpecialFolders(() => props.vault)
const { android } = useVaults()
</script>

<template>
  <div class="field">
    <FluffmindCheckbox
      v-model="show"
      :label="t('settings.vault.specialFolders')"
      :help="t(android ? 'phone.settings.vault.specialFoldersHelp' : 'settings.vault.specialFoldersHelp')"
    />
  </div>
</template>
