<script setup lang="ts">
import { useI18n } from 'vue-i18n'

import { isBoard, type NoteDetail } from '../../utils/shell'

// The right rail landmark "Linked notes": the backlinks for now; UI-5 adds the Backlinks /
// Outgoing / Outline tabs and UI-6 the local graph.
const props = defineProps<{ vault: string, id: string }>()

const { t } = useI18n()
const { onNoteClick } = useShell()
// Mounted per note (layouts/default.vue keys it), so plain component state (see NotePane).
const data = ref<NoteDetail | null>(null)
$fetch<NoteDetail>(noteApi(props.vault, props.id)).then((d) => {
  data.value = d
}, () => {})
const backlinks = computed(() => data.value?.backlinks ?? [])
</script>

<template>
  <!-- A note only: not a board (wide page), not a missing note. -->
  <aside v-if="data && !isBoard(data.note)" class="rail" :aria-label="t('shell.rail')">
    <h2 class="sb-label rail-label">
      <span>{{ t('notePage.backlinks') }}</span><span class="micro">{{ backlinks.length }}</span>
    </h2>
    <NuxtLink
      v-for="b in backlinks"
      :key="b.id"
      :to="notePath(vault, b.id)"
      class="link-item"
      @click="onNoteClick($event, vault, b.id)"
    >
      <strong>{{ b.title }}</strong>
      <span>{{ `${b.id}.md` }}</span>
    </NuxtLink>
    <p v-if="!backlinks.length" class="caption">
      {{ t('shell.noBacklinks') }}
    </p>
  </aside>
</template>
