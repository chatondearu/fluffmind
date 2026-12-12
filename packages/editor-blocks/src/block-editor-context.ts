import type { InjectionKey, Ref } from 'vue'

import type { CodeHighlight } from './code-highlight'
import type { EditorFiles } from './files'
import type { PreviewLinks } from './inline-dom'
import type { InlinePromptKind } from './inline-prompt'
import type { BlockNode } from './types'

/** The slash or "Turn into" menu open for a block: the listbox and its active option ids. */
export interface OpenBlockMenu {
  blockId: string
  listId: string
  activeId: string
}

/** A block's keyboard surface. `focus(offset)`: a line block's offset is in its raw Markdown line; undefined = the end. */
export interface BlockSurface {
  focus: (offset?: number) => void
  getOffset: () => number
  /** The block menu's "Edit" (an image block): its fields, focused. */
  edit?: () => void
}

export interface BlockEditorContext {
  blockIndex: Ref<number | null>
  blocks: Ref<BlockNode[]>
  registerSurface: (blockId: string, surface: BlockSurface) => void
  unregisterSurface: (blockId: string) => void
  vaultNotes: Ref<Array<{ id: string, title: string }>>
  requestInlinePrompt: (kind: InlinePromptKind) => Promise<string | null>
  readonly: Ref<boolean>
  /** How rendered lines resolve and link wikilinks and tags. */
  preview: Ref<PreviewLinks | undefined>
  menu: Ref<OpenBlockMenu | null>
  /** A key in a block: the open menu takes it first; true when it did. */
  menuKeydown: (event: KeyboardEvent) => boolean
  /** ⌘/ and the block handle: the block menu (Edit, Turn into, Delete) for this block. */
  openBlockMenu: (blockId: string, anchor: DOMRect) => void
  /** The host's vault files (image targets, uploads); undefined: none. */
  files: Ref<EditorFiles | undefined>
  /** The host's code highlighter for unfocused code blocks; undefined: plain text. */
  highlight: Ref<CodeHighlight | undefined>
  /** Uploads `files` into lines after this block, in order (paste, drop, picker): images, or chips. */
  insertFiles: (afterBlockId: string, files: File[], pasted?: boolean) => void
  /** "Show as embed" / "Show as link": the file line as the other kind (`toggleFileBlock`), focused. */
  toggleFile: (blockId: string) => void
}

export const blockEditorContextKey: InjectionKey<BlockEditorContext> = Symbol('blockEditorContext')
