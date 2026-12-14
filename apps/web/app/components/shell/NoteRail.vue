<script setup lang="ts">
import { FluffmindTabs, useToast } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { backlinkContext, LOCAL_GRAPH, localGraphLayout, uniqueOutgoing } from '../../utils/note-rail'
import { isBoard, noteTags, resolveWikilink, tagColor, type NoteDetail, wikilinkHasPath, wikilinkNote } from '../../utils/shell'

// The right rail "Linked notes" (PRD-044 UI-5, prototype railHtml): Backlinks (with the
// line that links here), Outgoing (a bare name creates its note; a path that matches
// nothing says so), Outline (the left pane's headings, live), then the local graph
// (depth 1). Below 1280px it sits under the note (shell.css).
const props = defineProps<{ vault: string, id: string }>()

const { t } = useI18n()
const toast = useToast()
const { onNoteClick, createNote, go } = useShell()
const { readOnly } = useVaults()
const { data: vaultData } = useVaultNotes(() => props.vault)
const outline = useNoteOutline()
const tab = ref('backlinks')

// Mounted per note (layouts/default.vue keys it), so plain component state (see NotePane).
const data = ref<NoteDetail | null>(null)
const context = ref<Record<string, string>>({})
const notes = computed(() => vaultData.value?.notes ?? [])

const backlinks = computed(() => {
  const seen = new Set<string>()
  return (data.value?.backlinks ?? []).filter(b => !seen.has(b.id) && seen.add(b.id))
})

$fetch<NoteDetail>(noteApi(props.vault, props.id)).then(async (d) => {
  data.value = d
  // shortcut: one request per backlink (the first 20) for its context line; move the line
  // into the read answer if notes with many backlinks get slow.
  const lines = await Promise.all(backlinks.value.slice(0, 20).map(b =>
    $fetch<NoteDetail>(noteApi(props.vault, b.id)).then(
      n => [b.id, backlinkContext(n.note.content, props.id, target => resolveWikilink(target, notes.value, b.id))] as const,
      () => [b.id, ''] as const,
    )))
  context.value = Object.fromEntries(lines)
}, () => {})
const outgoing = computed(() => uniqueOutgoing(data.value?.links ?? []))
const headings = computed(() => outline.value?.vault === props.vault && outline.value.id === props.id ? outline.value.items : [])
const titleOf = (id: string) => notes.value.find(n => n.id === id)?.title ?? id.split('/').pop()!

const tabs = computed(() => [
  { value: 'backlinks', label: t('notePage.rail.backlinks', { n: backlinks.value.length }) },
  { value: 'outgoing', label: t('notePage.rail.outgoing', { n: outgoing.value.length }) },
  { value: 'outline', label: t('notePage.rail.outline') },
])

const neighbours = computed(() => {
  const ids = [...outgoing.value.flatMap(l => l.resolvedId ? [l.resolvedId] : []), ...backlinks.value.map(b => b.id)]
  return localGraphLayout([...new Set(ids)].filter(id => id !== props.id))
})
const centre = { x: LOCAL_GRAPH.width / 2, y: LOCAL_GRAPH.height / 2 }
const nodeColour = (id: string) => {
  const note = notes.value.find(n => n.id === id)
  return `var(--fm-tag-${tagColor((note && noteTags(note)[0]) || 'note')}-fg)`
}

/** Outline: the caret goes to the heading in the note. */
function jump(blockId: string) {
  document.querySelector<HTMLElement>(`.pane[data-pane="0"] [data-block-id="${CSS.escape(blockId)}"] [data-testid="block-text"]`)?.focus()
}

function create(target: string) {
  if (wikilinkHasPath(target)) {
    toast.show(t('notePage.linkNotFound', { path: wikilinkNote(target) }), 'error')
    return
  }
  // `[[n#Heading]]` creates `n`; `[[#Heading]]` names no note.
  const name = wikilinkNote(target)
  if (name && !readOnly.value) void createNote(props.vault, name)
}
</script>

<template>
  <!-- A note only: not a board (wide page), not a missing note. -->
  <aside v-if="data && !isBoard(data.note)" class="rail" :aria-label="t('shell.rail')">
    <FluffmindTabs v-model="tab" :tabs="tabs" :label="t('shell.rail')">
      <template #backlinks>
        <NuxtLink
          v-for="b in backlinks"
          :key="b.id"
          :to="notePath(vault, b.id)"
          class="link-item"
          @click="onNoteClick($event, vault, b.id)"
        >
          <strong>{{ b.title }}</strong>
          <span>{{ context[b.id] ?? '' }}</span>
        </NuxtLink>
        <p v-if="!backlinks.length" class="caption">
          {{ t('shell.noBacklinks') }}
        </p>
      </template>
      <template #outgoing>
        <template v-for="link in outgoing" :key="link.resolvedId ?? link.target">
          <NuxtLink
            v-if="link.resolvedId"
            :to="notePath(vault, link.resolvedId)"
            class="link-item"
            @click="onNoteClick($event, vault, link.resolvedId)"
          >
            <strong>{{ titleOf(link.resolvedId) }}</strong>
            <span>{{ `${link.resolvedId}.md` }}</span>
          </NuxtLink>
          <a v-else href="#" class="link-item" @click.prevent="create(link.target)">
            <strong class="wikilink unresolved">{{ link.target }}</strong>
            <span>{{ wikilinkHasPath(link.target) ? t('notePage.rail.notFound') : t('notePage.rail.toCreate') }}</span>
          </a>
        </template>
        <p v-if="!outgoing.length" class="caption">
          {{ t('notePage.rail.noOutgoing') }}
        </p>
      </template>
      <template #outline>
        <nav v-if="headings.length" class="outline" :aria-label="t('notePage.rail.outline')">
          <a
            v-for="h in headings"
            :key="h.blockId"
            href="#"
            :style="{ paddingLeft: `${(Math.min(h.level, 3) - 1) * 0.75 + 0.5}rem` }"
            @click.prevent="jump(h.blockId)"
          >{{ h.text }}</a>
        </nav>
        <p v-else class="caption">
          {{ t('notePage.rail.noHeadings') }}
        </p>
      </template>
    </FluffmindTabs>
    <div class="sb-label rail-graph-label">
      <span>{{ t('notePage.rail.localGraph') }}</span>
      <NuxtLink class="caption" :to="`/v/${encodeURIComponent(vault)}/graph`">
        {{ t('notePage.rail.openGraph') }}
      </NuxtLink>
    </div>
    <svg
      class="graph-svg"
      :viewBox="`0 0 ${LOCAL_GRAPH.width} ${LOCAL_GRAPH.height}`"
      role="img"
      :aria-label="t('notePage.rail.graphLabel', { title: data.note.title, n: neighbours.length })"
    >
      <line v-for="p in neighbours" :key="`l-${p.id}`" :x1="centre.x" :y1="centre.y" :x2="p.x" :y2="p.y" />
      <g v-for="p in neighbours" :key="p.id" data-testid="graph-node" @click="go(vault, p.id)">
        <circle :cx="p.x" :cy="p.y" r="5" :style="{ fill: nodeColour(p.id) }" />
        <text :x="p.x" :y="p.y + 17" text-anchor="middle">{{ titleOf(p.id).slice(0, 18) }}</text>
      </g>
      <g class="current">
        <circle :cx="centre.x" :cy="centre.y" r="7" />
        <text :x="centre.x" :y="centre.y + 20" text-anchor="middle">{{ data.note.title.slice(0, 18) }}</text>
      </g>
    </svg>
  </aside>
</template>
