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
