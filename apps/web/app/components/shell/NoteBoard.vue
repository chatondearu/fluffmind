<script setup lang="ts">
import { FluffmindButton } from '@fluffmind/design-system/src/components'
import { parseKanbanMarkdown, serializeKanbanMarkdown } from '@fluffmind/kanban'
import type { KanbanBoard as KanbanBoardModel } from '@fluffmind/kanban'
import { useI18n } from 'vue-i18n'

import { noteTitle, type NoteDetail } from '../../utils/shell'

// A Kanban note shown as a board in the wide page container (moved from `/boards/`; UI-7
// restyles it and adds the Board / Markdown switch).
const props = defineProps<{ vault: string, note: NoteDetail['note'], readOnly: boolean }>()
const emit = defineEmits<{ saved: [] }>()

const { t } = useI18n()

const board = ref<KanbanBoardModel>(parseKanbanMarkdown(props.note.content))
const savedSnapshot = ref(serializeKanbanMarkdown(board.value))
const saving = ref(false)
const saveError = ref<string | null>(null)
const dirty = computed(() => serializeKanbanMarkdown(board.value) !== savedSnapshot.value)

async function save() {
  saving.value = true
  saveError.value = null
  try {
    const content = serializeKanbanMarkdown(board.value)
    await $fetch(noteApi(props.vault, props.note.id), { method: 'PUT', body: { content } })
    savedSnapshot.value = content
    emit('saved')
  }
  catch (err) {
    const data = (err as { data?: { message?: string } }).data
    saveError.value = data?.message ?? t('board.saveFailed')
  }
  finally {
    saving.value = false
  }
}
</script>

<template>
  <div class="page-spacer" />
  <div class="flex flex-wrap items-start justify-between gap-4">
    <div>
      <h1 class="page-title">
        {{ noteTitle(note) }}
      </h1>
      <p class="caption">
        {{ t('board.caption') }}
      </p>
    </div>
    <FluffmindButton v-if="!readOnly" :disabled="saving || !dirty" @click="save">
      {{ saving ? t('board.saving') : dirty ? t('board.save') : t('board.saved') }}
    </FluffmindButton>
  </div>
  <KanbanBoard v-model="board" />
  <p v-if="saveError" class="mt-4 md3-body-md text-error">
    {{ saveError }}
  </p>
</template>
