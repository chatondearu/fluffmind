// The Blocks mode's code-block highlighter (card code-block-highlighting, ADR-030 § 1): the source
// view's grammar and `syntax` roles, as plain tokens the block renders as DOM text. Loaded by a
// dynamic import() the first time a code block asks (`NoteEditor.vue`); each fence language is its
// own lazy chunk (language-data).
import { LanguageDescription } from '@codemirror/language'
import { languages } from '@codemirror/language-data'
import { highlightCode, tagHighlighter } from '@lezer/highlight'

import { SYNTAX_RULES } from './syntax'

export interface HighlightToken {
  text: string
  /** A DESIGN.md `syntax` role, or empty (plain text). */
  role: string
}

const highlighter = tagHighlighter(SYNTAX_RULES.map(({ tag, role }) => ({ tag, class: role })))
// A node can carry its parent's role too ("heading mark"): the later rule wins, as in the theme.
const rank = new Map(SYNTAX_RULES.map(({ role }, i) => [role as string, i]))

function pickRole(classes: string): string {
  let best = ''
  for (const role of classes.split(' ')) {
    if ((rank.get(role) ?? -1) > (rank.get(best) ?? -1)) best = role
  }
  return best
}

/** `code` as lines of tokens in the language of the fence's `lang`; null when unknown or on failure. */
export async function highlightLines(code: string, lang: string | null): Promise<HighlightToken[][] | null> {
  const name = /\S*/.exec(lang ?? '')![0]
  const found = name ? LanguageDescription.matchLanguageName(languages, name, true) : null
  if (!found) return null
  try {
    const support = found.support ?? await found.load()
    const lines: HighlightToken[][] = [[]]
    highlightCode(code, support.language.parser.parse(code), highlighter, (text, classes) => {
      lines[lines.length - 1]!.push({ text, role: pickRole(classes) })
    }, () => lines.push([]))
    return lines
  }
  catch {
    return null
  }
}
