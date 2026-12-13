// The Markdown source view's pure parts (ADR-030): the Obsidian syntax the Markdown grammar does
// not know, and the frontmatter's fold range. No CodeMirror import here, so they test in Node.
import type { InjectionKey } from 'vue'

/** `![[target]]`: an embed. */
export const EMBED = /!\[\[[^\]\n]+\]\]/g
/** `[[target]]` not preceded by `!`: a wikilink. */
export const WIKILINK = /(?<!!)\[\[[^\]\n]+\]\]/g
/** `[!note]`, `[!warning]-`: a callout's marker. */
export const CALLOUT = /\[![\w-]+\][+-]?/g
/**
 * `#tag`, `#area/sub`, `#2024` after a space or at a line start: the server's `extract_tags`
 * classes. Code, headings, links and wikilinks are left out by the view (`index.ts`).
 */
export const TAG = /(?<=^|\p{White_Space})#[\p{Alphabetic}\p{N}_/-]+/gmu

/** Where a link opened from the source view goes (card markdown-source-wikilink-click). */
export type LinkOpen = 'here' | 'tab' | 'right'

/** The note pane's link opener, given to the source view (`NotePane` provides it). */
export const openSourceLink: InjectionKey<(target: string, how: LinkOpen) => void> = Symbol('openSourceLink')

/**
 * The target of the wikilink or embed (`[[t]]`, `[[t|alias]]`, `![[t]]`) around character `offset`
 * of `line` (its two ends included, so a caret right after `]]` counts): the text before `|`,
 * trimmed, as the Rendered view's `data-target`. `null` when no link is there.
 */
export function linkAt(line: string, offset: number): string | null {
  for (const m of line.matchAll(/!?\[\[([^\]\n]+)\]\]/g)) {
    if (offset < m.index) break
    if (offset <= m.index + m[0].length) return m[1]!.split('|')[0]!.trim() || null
  }
  return null
}

const DASHES = /^---[ \t]*$/

/**
 * The closing line (1-based) of the frontmatter block: line 1 is `---` and the next `---` line
 * closes it (a `---` inside a fence of the body is never reached: the first one closes).
 * `null` without a block or when unclosed.
 * `line(n)` gives line `n`'s text, `undefined` past the end.
 */
export function frontmatterEnd(line: (n: number) => string | undefined): number | null {
  if (!DASHES.test(line(1) ?? '')) return null
  for (let n = 2; ; n++) {
    const text = line(n)
    if (text === undefined) return null
    if (DASHES.test(text)) return n
  }
}
