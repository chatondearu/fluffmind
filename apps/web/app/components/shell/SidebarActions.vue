<script setup lang="ts">
import { useI18n } from 'vue-i18n'

import { MOD } from '../../composables/useShell'

// Search, New note (not on a read-only vault), Today's note, Graph.
defineProps<{ readOnly: boolean }>()
const emit = defineEmits<{ search: [], newNote: [], today: [] }>()

const { t } = useI18n()
const vault = useVaultId()
const searchKeys = `${MOD}K`
</script>

<template>
  <button type="button" class="sb-row" @click="emit('search')">
    <span class="i-lucide-search icon" aria-hidden="true" />
    <span class="grow">{{ t('sidebar.search') }}</span>
    <kbd>{{ searchKeys }}</kbd>
  </button>
  <button v-if="!readOnly" type="button" class="sb-row" @click="emit('newNote')">
    <span class="i-lucide-plus icon" aria-hidden="true" />
    <span class="grow">{{ t('tree.newNote') }}</span>
  </button>
  <button type="button" class="sb-row" @click="emit('today')">
    <span class="i-lucide-calendar icon" aria-hidden="true" />
    <span class="grow">{{ t('sidebar.today') }}</span>
  </button>
  <!-- RouterLink sets aria-current="page" on the graph page itself. -->
  <NuxtLink :to="`/v/${encodeURIComponent(vault)}/graph`" class="sb-row">
    <span class="i-lucide-git-fork icon" aria-hidden="true" />
    <span class="grow">{{ t('sidebar.graph') }}</span>
  </NuxtLink>
</template>
