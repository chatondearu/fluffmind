import type { Component } from 'vue'

import CalloutBlock from './components/blocks/CalloutBlock.vue'
import CodeBlock from './components/blocks/CodeBlock.vue'
import DividerBlock from './components/blocks/DividerBlock.vue'
import FallbackBlock from './components/blocks/FallbackBlock.vue'
import FileBlock from './components/blocks/FileBlock.vue'
import ImageBlock from './components/blocks/ImageBlock.vue'
import LineBlock from './components/blocks/LineBlock.vue'
import MermaidBlock from './components/blocks/MermaidBlock.vue'
import NoteLinkBlock from './components/blocks/NoteLinkBlock.vue'
import TableBlock from './components/blocks/TableBlock.vue'
import { defineBlock } from './registry'

let registered = false

/** Register built-in block Vue components (#59). */
export function registerDefaultBlocks(): void {
  if (registered) {
    return
  }
  registered = true
  // One component for every live-preview line: a type change while typing keeps the
  // same element (and the caret).
  for (const type of ['paragraph', 'heading', 'bulletList', 'orderedList', 'taskList', 'blockquote'] as const)
    defineBlock({ type, component: LineBlock as Component })
  defineBlock({ type: 'callout', component: CalloutBlock as Component })
  defineBlock({ type: 'divider', component: DividerBlock as Component })
  defineBlock({ type: 'image', component: ImageBlock as Component })
  defineBlock({ type: 'file', component: FileBlock as Component })
  defineBlock({ type: 'code', component: CodeBlock as Component })
  defineBlock({ type: 'mermaid', component: MermaidBlock as Component })
  defineBlock({ type: 'table', component: TableBlock as Component })
  defineBlock({ type: 'noteLink', component: NoteLinkBlock as Component })
  defineBlock({ type: 'fallback', component: FallbackBlock as Component })
}
