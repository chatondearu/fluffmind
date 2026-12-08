import type { BlockNode } from '@fluffmind/editor-blocks/src/types'
import type { Ref } from 'vue'

import { isDocumentEmpty } from './note-document'
import { parseNoteSourceFile } from './note-source'
import { blocksWithTitle, documentMarkdown, isBodyEmpty, type TitleHeading } from './note-title'

export type EditorMode = 'blocks' | 'source'

/**
 * What a save writes; `null` = nothing worth a file (an empty note with no frontmatter).
 * `title` is the heading text; `heading` the first-line heading it was read from, written back
 * as is while the text is unchanged.
 */
export function resolvePayload(options: {
  title: Ref<string>
  heading?: Ref<TitleHeading | null>
  blocks: Ref<BlockNode[]>
  frontmatter?: Ref<Record<string, unknown>>
  editorMode?: Ref<EditorMode>
  sourceText?: Ref<string>
}): { content: string, frontmatter?: Record<string, unknown> } | { error: string } | null {
  if (options.editorMode?.value === 'source' && options.sourceText) {
    const parsed = parseNoteSourceFile(options.sourceText.value)
    if (parsed.error) {
      return { error: parsed.error }
    }
    const content = parsed.content
    if (!content.trim() && !options.title.value.trim() && Object.keys(parsed.frontmatter).length === 0) {
      return null
    }
    return {
      content,
      frontmatter: parsed.frontmatter,
    }
  }

  // A note may be frontmatter only (its title there): it saves with an empty body.
  const hasFrontmatter = Object.keys(options.frontmatter?.value ?? {}).length > 0
  const documentBlocks = blocksWithTitle(options.title.value, options.blocks.value)
  if (!hasFrontmatter && (isDocumentEmpty(documentBlocks) || (isBodyEmpty(options.blocks.value) && !options.title.value.trim()))) {
    return null
  }

  const content = documentMarkdown(options.heading?.value ?? null, options.title.value, options.blocks.value)
  if (!hasFrontmatter && !content.trim() && !options.title.value.trim()) {
    return null
  }

  return {
    content,
    frontmatter: options.frontmatter?.value,
  }
}

/**
 * Stable snapshot used to skip autosave when nothing meaningful changed.
 */
export function autosaveSnapshot(payload: {
  content: string
  frontmatter?: Record<string, unknown>
}): string {
  return JSON.stringify({
    content: payload.content,
    frontmatter: payload.frontmatter ?? {},
  })
}

export function shouldAutosave(nextSnapshot: string, lastSnapshot: string | null): boolean {
  return nextSnapshot !== lastSnapshot
}

export function frontmatterEqual(
  a: Record<string, unknown> | undefined,
  b: Record<string, unknown> | undefined,
): boolean {
  return JSON.stringify(a ?? {}) === JSON.stringify(b ?? {})
}
