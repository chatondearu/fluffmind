<script setup lang="ts">
// The one page container (brief § Page containers): note, tag view, missing note; `wide`
// (the board) keeps its left edge with no max width. Content is left-aligned.
defineProps<{ wide?: boolean }>()
</script>

<template>
  <div class="page" :class="{ 'page-wide': wide }" data-testid="page">
    <slot />
  </div>
</template>
