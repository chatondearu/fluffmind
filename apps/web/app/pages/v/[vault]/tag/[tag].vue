<script setup lang="ts">
import { useI18n } from 'vue-i18n'

import { noteTags, tagColor } from '../../../../utils/shell'

// The notes of one tag (PRD-044 UI-4, prototype tagPageHtml), opened from tag chips, the
// sidebar's Tags and the palette: `#tag` title, chip + count, one row per note with its path
// and tags, in the page container.
// One page per vault and tag: its notes fetch never changes vault under it.
definePageMeta({ key: route => route.path })

const { t } = useI18n()
const route = useRoute()
const vault = computed(() => String(route.params.vault))
const tag = computed(() => String(route.params.tag))
watch(vault, v => rememberVaultId(v), { immediate: true })
const { onNoteClick } = useShell()
const { data } = useVaultNotes(vault)
const notes = computed(() => (data.value?.notes ?? []).filter(n => noteTags(n).includes(tag.value)))
useViewTitle(() => `#${tag.value}`)
</script>

<template>
  <section class="pane" :aria-label="`#${tag}`">
    <ShellPaneHeader :folders="[t('sidebar.tags')]" :current="`#${tag}`" />
    <ShellPage>
      <div class="page-spacer" />
      <h1 class="page-title">
        {{ `#${tag}` }}
      </h1>
      <p class="caption tag-caption">
        <NuxtLink :to="route.path" class="tag" :data-c="tagColor(tag)" data-testid="tag-chip">{{ `#${tag}` }}</NuxtLink>
        · {{ t('shell.tagCount', { n: notes.length }, notes.length) }}
      </p>
      <NuxtLink
        v-for="note in notes"
        :key="note.id"
        :to="notePath(vault, note.id)"
        class="link-item"
        @click="onNoteClick($event, vault, note.id)"
      >
        <strong>{{ note.title }}</strong>
        <span>{{ `${note.id}.md · ${noteTags(note).map(x => `#${x}`).join(' ')}` }}</span>
      </NuxtLink>
    </ShellPage>
  </section>
</template>
