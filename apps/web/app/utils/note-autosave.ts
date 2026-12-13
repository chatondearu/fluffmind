import type { BlockNode } from '@fluffmind/editor-blocks/src/types'
import type { Ref } from 'vue'

import { isDocumentEmpty } from './note-document'
import { parseNoteSourceFile, splitNoteSource } from './note-source'
import { blocksWithTitle, documentMarkdown, isBodyEmpty, type TitleHeading } from './note-title'

export type EditorMode = 'blocks' | 'source'

/** `frontmatterText`: Markdown mode's frontmatter as typed, fences included. */
export interface NotePayload {
  content: string
  frontmatter?: Record<string, unknown>
  frontmatterText?: string
}

export interface NoteSaveBody {
  content: string
  frontmatter?: Record<string, unknown>
  frontmatterText?: string
  expectedContentHash?: string
}

/**
 * The save's fields. Markdown mode sends the frontmatter as typed where the note's read gave
 * one (`typed`, PRD-049 D17: the binary writes it byte for byte); else, as an older server
 * reads it, the properties.
 */
export function saveFields(payload: NotePayload, options: {
  frontmatter?: Ref<Record<string, unknown>>
  editorMode?: Ref<EditorMode>
  typed?: boolean
}): NoteSaveBody {
  const source = options.editorMode?.value === 'source'
  if (source && options.typed && payload.frontmatterText !== undefined)
    return { content: payload.content, frontmatterText: payload.frontmatterText }
  if (!options.frontmatter) return { content: payload.content }
  return {
    content: payload.content,
    frontmatter: source && payload.frontmatter ? payload.frontmatter : options.frontmatter.value,
  }
}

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
}): NotePayload | { error: string } | null {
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
      frontmatterText: splitNoteSource(options.sourceText.value).frontmatterText,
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
export function autosaveSnapshot(payload: NotePayload): string {
  return JSON.stringify({
    content: payload.content,
    frontmatter: payload.frontmatter ?? {},
    // A comment or a quote typed in Markdown mode is an edit too.
    frontmatterText: payload.frontmatterText,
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
