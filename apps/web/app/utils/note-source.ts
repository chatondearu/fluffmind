import { Document, isScalar, parseDocument, visit } from 'yaml'

import { i18n } from '../composables/useLocale'

export interface ParsedNoteSource {
  frontmatter: Record<string, unknown>
  content: string
  /** The top-level `title` scalar as written (`2024-01-02`, `1e3`), for the note title rule. */
  titleText?: string
  error?: string
}

/**
 * gray-matter's fences, as the binary splits a file (`parser.rs` `split_frontmatter`):
 * `---` plus an optional language, closed by the first `\n---`, one line ending dropped
 * after it. An unclosed block stays content (the binary ignores its title too).
 */
function splitFence(raw: string): { block: string, language: string, content: string } | null {
  if (!raw.startsWith('---') || raw.startsWith('----')) return null
  const rest = raw.slice(3)
  const newline = rest.indexOf('\n')
  if (newline < 0) return null
  const language = rest.slice(0, rest[newline - 1] === '\r' ? newline - 1 : newline)
  const body = language.trim() ? rest.slice(language.length) : rest
  const close = body.indexOf('\n---')
  if (close < 0) return null
  const after = body.slice(close + 4).replace(/^\r/, '').replace(/^\n/, '')
  // A CRLF block ends with a lone `\r` (before the closing `\n---`): line endings go to `\n`.
  return { block: body.slice(0, close).replace(/\r(?=\n|$)/g, ''), language: language.trim().toLowerCase(), content: after }
}

/** A note's frontmatter as written (fences included, `''`: none) and the properties it read as. */
export interface WrittenFrontmatter {
  text: string
  data: Record<string, unknown>
}

/** The frontmatter as typed, fences included, and the body, cut where `splitFence` cuts. */
export function splitNoteSource(raw: string): { frontmatterText: string, content: string } {
  if (raw.charCodeAt(0) === 0xFEFF) raw = raw.slice(1)
  const fence = splitFence(raw)
  if (!fence) return { frontmatterText: '', content: raw }
  return { frontmatterText: raw.slice(0, raw.length - fence.content.length), content: fence.content }
}

/**
 * A board's written frontmatter once a save answers (`answered`: the text the binary wrote).
 * On the board, a newer text typed in Markdown mode since that save was sent (a slow write, a
 * remote relay) stays: the answer of the older one never replaces it, so it is still saved.
 */
export function writtenAfterSave(
  current: WrittenFrontmatter | null,
  sent: { frontmatter: Record<string, unknown>, frontmatterText?: string },
  answered: string | undefined,
  markdown: boolean,
): WrittenFrontmatter | null {
  if (!markdown && current && sent.frontmatterText !== undefined && current.text !== sent.frontmatterText) return current
  return typeof answered === 'string' ? { text: answered, data: JSON.parse(JSON.stringify(sent.frontmatter)) } : null
}

/**
 * Markdown mode's file (PRD-049 D17): the frontmatter as last read or saved, byte for byte,
 * while the properties are still what it read as; else rebuilt from them.
 */
export function noteSourceText(frontmatter: Record<string, unknown>, content: string, written: WrittenFrontmatter | null): string {
  if (written && JSON.stringify(written.data) === JSON.stringify(frontmatter)) return written.text + content
  return buildNoteSourceFile(frontmatter, content)
}

/**
 * Build a note file with optional YAML frontmatter.
 * Browser-safe (no gray-matter / Node Buffer).
 */
export function buildNoteSourceFile(frontmatter: Record<string, unknown>, content: string): string {
  if (Object.keys(frontmatter).length === 0) {
    return content
  }
  // A list of plain values reads as Foam and Obsidian write it: `tags: [a, b]`.
  const doc = new Document(frontmatter)
  visit(doc, {
    Seq(_, node) {
      if (node.items.every(item => isScalar(item))) node.flow = true
    },
  })
  const yaml = doc.toString({
    lineWidth: 0,
    defaultKeyType: 'PLAIN',
    defaultStringType: 'PLAIN',
    flowCollectionPadding: false,
  }).trimEnd()
  const body = content.replace(/^\r?\n/, '')
  return `---\n${yaml}\n---\n${body}`
}

/**
 * Parse a note file into frontmatter + markdown body.
 * Browser-safe (no gray-matter / Node Buffer).
 */
export function parseNoteSourceFile(raw: string): ParsedNoteSource {
  // The binary drops a byte order mark, as gray-matter does.
  if (raw.charCodeAt(0) === 0xFEFF) raw = raw.slice(1)
  const fence = splitFence(raw)
  if (!fence) {
    return { frontmatter: {}, content: raw }
  }

  try {
    let data: unknown
    let titleText: string | undefined
    if (fence.language === 'json') {
      data = JSON.parse(fence.block)
    }
    else if (fence.language === '' || fence.language === 'yaml' || fence.language === 'yml') {
      const doc = parseDocument(fence.block)
      if (doc.errors[0]) throw doc.errors[0]
      data = doc.toJS()
      const title = doc.get('title', true)
      if (isScalar(title) && title.value !== null) titleText = title.source ?? String(title.value)
    }
    else {
      throw new Error(`unsupported frontmatter language "${fence.language}"`)
    }
    if (data === null || data === undefined) {
      return { frontmatter: {}, content: fence.content }
    }
    if (typeof data !== 'object' || Array.isArray(data)) {
      return {
        frontmatter: {},
        content: raw,
        error: i18n.global.t('note.frontmatterNotMapping'),
      }
    }
    return {
      frontmatter: data as Record<string, unknown>,
      content: fence.content,
      ...(titleText === undefined ? {} : { titleText }),
    }
  }
  catch (error) {
    return {
      frontmatter: {},
      content: raw,
      error: error instanceof Error ? error.message : i18n.global.t('note.frontmatterInvalid'),
    }
  }
}
