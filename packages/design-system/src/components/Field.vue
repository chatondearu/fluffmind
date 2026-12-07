<script setup lang="ts">
import { computed, useId } from 'vue'

// Label above, help and error below (DESIGN.md § Forms). The control comes from the
// slot and gets `id`, `describedby` and `invalid` to set `aria-describedby` / `aria-invalid`.
interface Props {
  label?: string
  help?: string
  error?: string
  id?: string
}

const props = defineProps<Props>()

const autoId = useId()
const id = computed(() => props.id ?? autoId)
const describedby = computed(() => [
  props.error ? `${id.value}-error` : '',
  props.help ? `${id.value}-help` : '',
].filter(Boolean).join(' ') || undefined)
const framed = computed(() => !!(props.label || props.help || props.error))
</script>

<template>
  <div v-if="framed" class="grid gap-1">
    <label v-if="label" :for="id" class="text-ui font-medium text-ink font-sans">{{ label }}</label>
    <slot :id="id" :describedby="describedby" :invalid="!!error" />
    <p v-if="error" :id="`${id}-error`" class="m-0 text-caption text-error font-sans">
      {{ error }}
    </p>
    <p v-if="help" :id="`${id}-help`" class="m-0 text-caption text-slate font-sans">
      {{ help }}
    </p>
  </div>
  <slot v-else :id="id" :describedby="describedby" :invalid="false" />
</template>
