<script setup lang="ts">
import { FluffmindIconButton, FluffmindMenu } from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

// The note `⋯` menu: the same items on a sidebar row and in the top bar (prototype noteMenu),
// from `RowMenuItems` (PRD-047 D1a). Attributes (class) go to the `⋯` button.
defineOptions({ inheritAttrs: false })

const props = withDefaults(defineProps<{
  vault: string
  id: string
  title: string
  /** Accessible name of the `⋯` button. */
  label: string
  size?: 'sm' | 'md' | 'lg'
  /** The mobile bottom bar's menu: "Attach file" opens the editor's picker (ADR-026). */
  attach?: (() => void) | null
}>(), { size: 'md', attach: null })

const { t } = useI18n()
</script>

<template>
  <FluffmindMenu :label="t('shell.actionsFor', { title })" align="end">
    <template #trigger>
      <FluffmindIconButton :label="label" :size="size" v-bind="$attrs">
        <span class="i-lucide-ellipsis" aria-hidden="true" />
      </FluffmindIconButton>
    </template>
    <ShellRowMenuItems :vault="props.vault" kind="note" :path="props.id" :title="title" :attach="attach" />
  </FluffmindMenu>
</template>
