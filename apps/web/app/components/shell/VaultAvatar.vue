<script setup lang="ts">
import { tagColor } from '../../utils/shell'

// A vault's letter in its tag tint (the prototype's avatar).
const props = defineProps<{ vault: { id: string, name: string } }>()
const letter = computed(() => props.vault.name.charAt(0).toUpperCase())
</script>

<template>
  <span class="avatar" :data-c="tagColor(vault.id)" aria-hidden="true" data-testid="vault-avatar">{{ letter }}</span>
</template>
