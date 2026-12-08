<script setup lang="ts">
import { nextTick, ref, watch } from 'vue'

// The slash menu and the "Turn into" menu: a listbox whose active option the focused block
// names (`aria-activedescendant`), so the caret stays in the block. Keys: BlockEditor.
export interface MenuOption {
  id: string
  label: string
  hint?: string
  danger?: boolean
  /** A separator above it. */
  separated?: boolean
}

const props = defineProps<{
  id: string
  label: string
  heading: string
  options: MenuOption[]
  active: number
  anchorRect: DOMRect | null
}>()

const emit = defineEmits<{
  select: [index: number]
}>()

const el = ref<HTMLElement | null>(null)
const style = ref<Record<string, string>>({})

// Below the block, or above it when there is no room (and never off screen).
watch(() => [props.anchorRect, props.options.length] as const, async () => {
  const r = props.anchorRect
  if (!r) return
  style.value = { top: `${r.bottom + 4}px`, left: `${r.left}px` }
  await nextTick()
  const h = el.value?.offsetHeight ?? 0
  const w = el.value?.offsetWidth ?? 0
  const top = r.bottom + 4 + h > window.innerHeight - 8 ? Math.max(8, r.top - h - 4) : r.bottom + 4
  style.value = { top: `${top}px`, left: `${Math.max(8, Math.min(r.left, window.innerWidth - w - 8))}px` }
}, { immediate: true })

watch(() => props.active, async () => {
  await nextTick()
  el.value?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' })
})
</script>

<template>
  <Teleport to="body">
    <div
      :id="id"
      ref="el"
      class="block-menu"
      role="listbox"
      :aria-label="label"
      :style="style"
      @mousedown.prevent
    >
      <div class="block-menu-label" role="presentation">
        {{ heading }}
      </div>
      <template v-for="(option, index) in options" :key="option.id">
        <div v-if="option.separated" class="block-menu-sep" role="presentation" />
        <div
          :id="option.id"
          class="block-menu-item"
          :class="{ danger: option.danger }"
          role="option"
          :aria-selected="index === active"
          @click="emit('select', index)"
        >
          <span class="grow">{{ option.label }}</span>
          <span v-if="option.hint" class="desc">{{ option.hint }}</span>
        </div>
      </template>
    </div>
  </Teleport>
</template>
