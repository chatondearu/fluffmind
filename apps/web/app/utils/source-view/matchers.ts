// The Markdown source view's pure parts (ADR-030): the Obsidian syntax the Markdown grammar does
// not know, and the frontmatter's fold range. No CodeMirror import here, so they test in Node.

/** `![[target]]`: an embed. */
export const EMBED = /!\[\[[^\]\n]+\]\]/g
/** `[[target]]` not preceded by `!`: a wikilink. */
export const WIKILINK = /(?<!!)\[\[[^\]\n]+\]\]/g
/** `[!note]`, `[!warning]-`: a callout's marker. */
export const CALLOUT = /\[![\w-]+\][+-]?/g
/** `#tag`, `#area/sub` after a space or at a line start, with at least one letter. */
export const TAG = /(?<=^|\s)#[\p{L}\d_/-]*\p{L}[\p{L}\d_/-]*/gmu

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
