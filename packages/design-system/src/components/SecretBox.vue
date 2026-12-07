<script setup lang="ts">
import { useToast } from '../toast'
import IconButton from './IconButton.vue'

// A secret or endpoint in monospace with a copy button (MCP endpoint, a new token, an
// invitation link). Copying toasts `copiedMessage`, or `copyFailedMessage` as an error.
interface Props {
  value: string
  /** Accessible name of the copy button, e.g. "Copy MCP endpoint". */
  copyLabel: string
  /**
   * Toast after a copy, e.g. "Copied: https://…/mcp". Never a token's value: the toast is a
   * `role="status"` live region, so screen readers would read the secret out.
   */
  copiedMessage: string
  copyFailedMessage: string
}

const props = defineProps<Props>()

const { copy } = useToast()
</script>

<template>
  <div data-testid="secret" class="flex items-center gap-2 rounded-md bg-surface-container py-1 pl-3 pr-1 font-mono text-caption text-ink">
    <span class="min-w-0 flex-1 break-all">{{ value }}</span>
    <IconButton :label="copyLabel" @click="copy(props.value, copiedMessage, copyFailedMessage)">
      <span class="i-lucide-copy" aria-hidden="true" />
    </IconButton>
  </div>
</template>
