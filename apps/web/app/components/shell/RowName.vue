<script setup lang="ts">
import { FluffmindTooltip } from '@fluffmind/design-system/src/components'
import { useEventListener, useResizeObserver } from '@vueuse/core'

// The name of a tree or "Pinned" row (DESIGN.md `sidebar-row`): one line that never widens
// the sidebar. When it does not fit it fades out (no ellipsis: it reads like the row's `⋯`)
// and the full name shows in a tooltip. The text stays whole in the DOM: a screen reader
// reads all of it.
// `tip`: a tooltip that always shows (a file row's name and size, MR2), cut or not.
const props = defineProps<{ text: string, tip?: string }>()

const el = ref<HTMLElement | null>(null)
const cut = ref(false)
function measure() {
  cut.value = !!el.value && el.value.scrollWidth > el.value.clientWidth
}
useResizeObserver(el, measure)
// A web font arriving late changes the text's width, not the span's.
useEventListener(document.fonts, 'loadingdone', measure)
watch(() => props.text, () => nextTick(measure))
</script>

<template>
  <FluffmindTooltip :text="tip ?? text" :disabled="!tip && !cut">
    <span ref="el" class="grow row-name" :class="{ cut }">{{ text }}</span>
  </FluffmindTooltip>
</template>
