<script setup lang="ts">
import { TabsContent, TabsList, TabsRoot, TabsTrigger } from 'reka-ui'

import type { SegmentOption } from '../types.ts'

// Underline tabs with ARIA tabs semantics (Reka: arrow keys, roving focus). Each panel
// is the slot named after its tab value: `<template #backlinks>…</template>`.
interface Props {
  modelValue: string
  tabs: SegmentOption[]
  /** Accessible name of the tab list, e.g. "Linked notes". */
  label: string
}

defineProps<Props>()

const emit = defineEmits<{
  'update:modelValue': [value: string]
}>()
</script>

<template>
  <TabsRoot :model-value="modelValue" class="font-sans" @update:model-value="emit('update:modelValue', String($event))">
    <TabsList :aria-label="label" class="mb-3 flex gap-3 border-b border-hairline">
      <TabsTrigger
        v-for="tab in tabs"
        :key="tab.value"
        :value="tab.value"
        class="-mb-px inline-flex items-center gap-1 border-x-0 border-b-2 border-t-0 border-solid border-transparent bg-transparent px-0 py-1.5 text-ui font-medium text-slate data-[state=active]:border-ink data-[state=active]:text-ink"
      >
        <span v-if="tab.icon" :class="tab.icon" aria-hidden="true" />
        {{ tab.label }}
      </TabsTrigger>
    </TabsList>
    <TabsContent v-for="tab in tabs" :key="tab.value" :value="tab.value">
      <slot :name="tab.value" />
    </TabsContent>
  </TabsRoot>
</template>
