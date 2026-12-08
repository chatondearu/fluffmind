<script setup lang="ts">
import { FluffmindButton } from '@fluffmind/design-system/src/components'
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'

import { SLASH_COMMANDS, type SlashCommand } from '../slash-commands'

const props = defineProps<{
  visible?: boolean
}>()

const emit = defineEmits<{
  delete: []
  copy: []
  changeType: [command: SlashCommand]
  menuOpenChange: [open: boolean]
}>()

const root = ref<HTMLElement | null>(null)
const typeMenuOpen = ref(false)

const isInteractive = computed(() => props.visible || typeMenuOpen.value)

watch(typeMenuOpen, (open) => {
  emit('menuOpenChange', open)
})

function selectType(command: SlashCommand) {
  emit('changeType', command)
  typeMenuOpen.value = false
}

function toggleTypeMenu() {
  typeMenuOpen.value = !typeMenuOpen.value
}

function onDocumentPointerDown(event: MouseEvent) {
  if (!typeMenuOpen.value) return
  const target = event.target
  if (!(target instanceof Node) || !root.value?.contains(target)) {
    typeMenuOpen.value = false
  }
}

onMounted(() => {
  document.addEventListener('mousedown', onDocumentPointerDown)
})

onUnmounted(() => {
  document.removeEventListener('mousedown', onDocumentPointerDown)
})
</script>

<template>
  <!-- Buttons keep the editor's focus (mousedown.prevent): the block stays the caret's home.
       Above the hovered block, so it never covers the text (or a link) under the pointer. -->
  <div
    ref="root"
    class="absolute bottom-full right-0 z-10 flex items-center gap-0.5 rounded-md border border-hairline bg-canvas p-0.5 shadow-subtle transition-opacity"
    :class="isInteractive ? 'opacity-100' : 'pointer-events-none opacity-0'"
  >
    <FluffmindButton
      variant="ghost"
      size="sm"
      title="Copier le bloc"
      @mousedown.prevent
      @click="emit('copy')"
    >
      Copier
    </FluffmindButton>
    <div class="relative">
      <FluffmindButton
        variant="ghost"
        size="sm"
        title="Changer le type"
        :aria-expanded="typeMenuOpen"
        @mousedown.prevent
        @click="toggleTypeMenu"
      >
        Type <span class="i-lucide-chevron-down" aria-hidden="true" />
      </FluffmindButton>
      <div
        v-if="typeMenuOpen"
        class="absolute right-0 top-full z-20 pt-1"
      >
        <div class="md3-menu flex max-h-48 min-w-40 flex-col overflow-y-auto p-1">
          <FluffmindButton
            v-for="command in SLASH_COMMANDS"
            :key="`${command.type}-${command.level ?? 0}`"
            variant="ghost"
            class="justify-start"
            @mousedown.prevent
            @click="selectType(command)"
          >
            {{ command.label }}
          </FluffmindButton>
        </div>
      </div>
    </div>
    <FluffmindButton
      variant="danger"
      size="sm"
      title="Supprimer le bloc"
      @mousedown.prevent
      @click="emit('delete')"
    >
      Suppr.
    </FluffmindButton>
  </div>
</template>
