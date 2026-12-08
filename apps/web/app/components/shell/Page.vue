<script setup lang="ts">
// The one page container (brief § Page containers): note, tag view, missing note; `wide`
// (the board) keeps its left edge with no max width. Content is left-aligned. Settings →
// Appearance → Note width: Readable (720px) or Full width (UI-5).
defineProps<{ wide?: boolean }>()
const width = useNoteWidth()
</script>

<template>
  <div class="page" :class="{ 'page-wide': wide, 'page-full': !wide && width === 'full' }" data-testid="page">
    <slot />
  </div>
</template>
