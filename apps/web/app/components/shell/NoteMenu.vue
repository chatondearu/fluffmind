<script setup lang="ts">
import {
  FluffmindIconButton,
  FluffmindMenu,
  FluffmindMenuItem,
  FluffmindMenuSeparator,
} from '@fluffmind/design-system/src/components'
import { useI18n } from 'vue-i18n'

import { MOD } from '../../composables/useShell'

// The note `⋯` menu: the same items on a sidebar row and in the top bar (prototype noteMenu).
// Attributes (class) go to the `⋯` button.
defineOptions({ inheritAttrs: false })

const props = withDefaults(defineProps<{
  vault: string
  id: string
  title: string
  /** Accessible name of the `⋯` button. */
  label: string
  readOnly?: boolean
  size?: 'sm' | 'md' | 'lg'
  /** The mobile bottom bar's menu: "Attach file" opens the editor's picker (ADR-026). */
  attach?: (() => void) | null
}>(), { readOnly: false, size: 'md', attach: null })

const { t } = useI18n()
const { state, go, openSplit, copyLink, showMarkdown } = useShell()
const { pins, toggle } = usePins(() => props.vault)
const pinned = computed(() => pins.value.includes(props.id))
</script>

<template>
  <FluffmindMenu :label="t('shell.actionsFor', { title })" align="end">
    <template #trigger>
      <FluffmindIconButton :label="label" :size="size" v-bind="$attrs">
        <span class="i-lucide-ellipsis" aria-hidden="true" />
      </FluffmindIconButton>
    </template>
    <FluffmindMenuItem v-if="attach" icon="i-lucide-paperclip" @select="attach()">
      {{ t('shell.attachFile') }}
    </FluffmindMenuItem>
    <FluffmindMenuItem icon="i-lucide-plus" :hint="t('shell.hint.newTab', { mod: MOD })" @select="go(props.vault, props.id, true)">
      {{ t('shell.menu.newTab') }}
    </FluffmindMenuItem>
    <FluffmindMenuItem icon="i-lucide-columns-2" :hint="t('shell.hint.split')" @select="openSplit(props.vault, props.id)">
      {{ t('shell.menu.openRight') }}
    </FluffmindMenuItem>
    <FluffmindMenuItem icon="i-lucide-link" @select="copyLink(props.id)">
      {{ t('shell.menu.copyLink') }}
    </FluffmindMenuItem>
    <FluffmindMenuItem icon="i-lucide-code" @select="showMarkdown(props.vault, props.id)">
      {{ t('shell.menu.showMarkdown') }}
    </FluffmindMenuItem>
    <!-- Not in the prototype, which shows pins but has no way to set them. -->
    <FluffmindMenuItem :icon="pinned ? 'i-lucide-star-off' : 'i-lucide-star'" @select="toggle(props.id)">
      {{ pinned ? t('shell.menu.unpin') : t('shell.menu.pin') }}
    </FluffmindMenuItem>
    <template v-if="!readOnly">
      <FluffmindMenuSeparator />
      <FluffmindMenuItem icon="i-lucide-pencil" @select="state.renaming = { vault: props.vault, id: props.id }">
        {{ t('shell.menu.rename') }}
      </FluffmindMenuItem>
      <FluffmindMenuItem icon="i-lucide-trash-2" danger @select="state.deleting = { vault: props.vault, id: props.id, title: props.title }">
        {{ t('shell.menu.delete') }}
      </FluffmindMenuItem>
    </template>
  </FluffmindMenu>
</template>
