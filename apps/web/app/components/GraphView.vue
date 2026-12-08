<script setup lang="ts">
import { FluffmindIconButton } from '@fluffmind/design-system/src/components'
import { createReusableTemplate, useMediaQuery } from '@vueuse/core'
import { useI18n } from 'vue-i18n'

import { colourKey, graphModel, layout, nextZoom, SMALL_GRAPH, viewBox } from '../utils/graph-layout'
import { noteTags, noteTitle, tagColor, vaultTags } from '../utils/shell'
import type { GraphData } from '../utils/vault-types'

// The global graph (PRD-044 UI-6, prototype graphPageHtml/drawGraph): a plain SVG laid out
// once with the prototype's force layout (ADR-023), the filters panel (over the graph; below
// it on mobile), zoom buttons that change the viewBox, and the same notes as a list for
// keyboard use. Native select and checkbox, as the prototype's panel (its screenshot).
const props = defineProps<{ vault: string, data: GraphData }>()

const { t } = useI18n()
const { go } = useShell()
const { data: vaultData } = useVaultNotes(() => props.vault)
// Same breakpoint as shell.css (768px): the panel goes below the graph, in DOM order too.
const mobile = useMediaQuery('(max-width: 47.99rem)')
const [DefineFilters, ReuseFilters] = createReusableTemplate()

const q = ref('')
const tag = ref('')
const orphans = ref(true)
const colourBy = ref<'tag' | 'folder' | 'none'>('tag')
const zoom = ref(1)
const hovered = ref<string | null>(null)
const current = lastNote(props.vault)

const notes = computed(() => new Map((vaultData.value?.notes ?? []).map(n => [n.id, n])))
const graphTitles = computed(() => new Map(props.data.nodes.map(n => [n.id, n.title])))
const titleOf = (id: string) => {
  const note = notes.value.get(id)
  return note ? noteTitle(note) : graphTitles.value.get(id) ?? id
}
const tagsOf = (id: string) => {
  const note = notes.value.get(id)
  return note ? noteTags(note) : []
}
const allTags = computed(() => vaultTags([...notes.value.values()]).map(([name]) => name))

const model = computed(() => graphModel(props.data.nodes.map(n => n.id), props.data.edges))
// Laid out once for the whole vault: the filters only hide or dim notes over these positions
// (the prototype lays out the filtered set again; same picture unfiltered).
const points = computed(() => layout(model.value.ids, model.value.edges))
const shown = computed(() => model.value.ids.filter(id =>
  (orphans.value || model.value.degree[id]) && (!tag.value || tagsOf(id).includes(tag.value))))
const edges = computed(() => {
  const set = new Set(shown.value)
  return model.value.edges.filter(([a, b]) => set.has(a) && set.has(b))
})
const box = computed(() => viewBox(shown.value.map(id => points.value[id]!), zoom.value))
// The hovered note's links, drawn over the others (a hover re-renders only these).
const lit = computed(() => hovered.value ? edges.value.filter(([a, b]) => a === hovered.value || b === hovered.value) : [])
// Thousands of overlapping labels say nothing: a large graph labels them from zoom 2, and
// always the hovered and current note (every title is in the list below and in <title>).
const labels = computed(() => shown.value.length <= SMALL_GRAPH || zoom.value >= 2)

const matches = (id: string) => !q.value || `${titleOf(id)} ${id}`.toLowerCase().includes(q.value.toLowerCase())
const fill = (id: string) => {
  const key = colourKey(colourBy.value, id, tagsOf(id))
  return key ? `var(--fm-tag-${tagColor(key)}-fg)` : 'var(--fm-slate)'
}
</script>

<template>
  <div class="graph-page">
    <DefineFilters>
      <form class="graph-panel" :aria-label="t('graph.filters')" @submit.prevent>
        <div class="graph-field">
          <label for="graph-q">{{ t('graph.filter') }}</label>
          <input id="graph-q" v-model="q" class="graph-input" :placeholder="t('graph.filterPlaceholder')">
        </div>
        <div class="graph-field">
          <label for="graph-tag">{{ t('graph.tag') }}</label>
          <select id="graph-tag" v-model="tag" class="graph-input">
            <option value="">
              {{ t('graph.allTags') }}
            </option>
            <option v-for="name in allTags" :key="name" :value="name">
              {{ name }}
            </option>
          </select>
        </div>
        <div class="graph-field">
          <label for="graph-colour">{{ t('graph.colourBy') }}</label>
          <select id="graph-colour" v-model="colourBy" class="graph-input">
            <option value="tag">
              {{ t('graph.colour.tag') }}
            </option>
            <option value="folder">
              {{ t('graph.colour.folder') }}
            </option>
            <option value="none">
              {{ t('graph.colour.none') }}
            </option>
          </select>
        </div>
        <label class="graph-check"><input v-model="orphans" type="checkbox"> {{ t('graph.orphans') }}</label>
        <p class="caption graph-help">
          {{ t('graph.help') }}
        </p>
      </form>
    </DefineFilters>

    <ReuseFilters v-if="!mobile" />
    <div class="graph-wrap">
      <svg
        class="graph-svg"
        :viewBox="box"
        role="img"
        :aria-label="t('graph.label', { n: shown.length, e: edges.length })"
      >
        <!-- v-memo: a hover or a filter change patches the few nodes it changes, not thousands. -->
        <line
          v-for="[a, b] in edges"
          :key="`${a}\n${b}`"
          v-memo="[points]"
          :x1="points[a]!.x"
          :y1="points[a]!.y"
          :x2="points[b]!.x"
          :y2="points[b]!.y"
        />
        <line
          v-for="[a, b] in lit"
          :key="`hl-${a}\n${b}`"
          class="hl"
          :x1="points[a]!.x"
          :y1="points[a]!.y"
          :x2="points[b]!.x"
          :y2="points[b]!.y"
        />
        <g
          v-for="id in shown"
          :key="id"
          v-memo="[points, id === current, matches(id), fill(id), titleOf(id), labels || id === hovered]"
          data-testid="graph-node"
          :class="{ current: id === current, dim: !matches(id) }"
          @click="go(vault, id)"
          @pointerenter="hovered = id"
          @pointerleave="hovered = null"
        >
          <circle
            :cx="points[id]!.x"
            :cy="points[id]!.y"
            :r="5 + Math.min(model.degree[id]!, 5)"
            :style="id === current ? undefined : { fill: fill(id) }"
          ><title>{{ titleOf(id) }}</title></circle>
          <text v-if="labels || id === hovered || id === current" :x="points[id]!.x" :y="points[id]!.y + 22" text-anchor="middle">{{ titleOf(id) }}</text>
        </g>
      </svg>
      <div class="graph-zoom" role="group" :aria-label="t('graph.zoom')">
        <FluffmindIconButton :label="t('graph.zoomOut')" @click="zoom = nextZoom(zoom, 0.8)">
          <span class="i-lucide-minus" aria-hidden="true" />
        </FluffmindIconButton>
        <FluffmindIconButton :label="t('graph.zoomIn')" @click="zoom = nextZoom(zoom, 1.25)">
          <span class="i-lucide-plus" aria-hidden="true" />
        </FluffmindIconButton>
        <FluffmindIconButton :label="t('graph.fit')" @click="zoom = nextZoom(zoom, 0)">
          <span class="i-lucide-maximize-2" aria-hidden="true" />
        </FluffmindIconButton>
      </div>
    </div>
    <ReuseFilters v-if="mobile" />

    <section class="graph-list" aria-labelledby="graph-list-h">
      <h2 id="graph-list-h" class="micro">
        {{ t('graph.list') }}
      </h2>
      <ul>
        <li v-for="id in shown" :key="id" v-memo="[titleOf(id), t('graph.links', model.degree[id]!)]">
          <NuxtLink :to="notePath(vault, id)">
            {{ titleOf(id) }}
          </NuxtLink>
          {{ ' ' }}
          <span class="caption">{{ t('graph.links', model.degree[id]!) }}</span>
        </li>
      </ul>
    </section>
  </div>
</template>
