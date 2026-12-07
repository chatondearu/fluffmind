<script setup lang="ts">
import EditableSurface from '@fluffmind/editor-blocks/src/components/EditableSurface.vue'
import { useI18n } from 'vue-i18n'

const model = defineModel<string>({ required: true })

const { t } = useI18n()
</script>

<template>
  <!-- The note title is the view's one h1 (DESIGN.md: page-title 40px / 600). -->
  <div role="heading" aria-level="1" class="mb-6 fm-page-title">
    <EditableSurface
      v-model="model"
      text-class="fm-page-title"
      :placeholder="t('notePage.untitled')"
      :multiline="false"
    />
  </div>
</template>

<style scoped>
:deep(.editable-surface) {
  min-height: 2.5rem;
}
</style>
