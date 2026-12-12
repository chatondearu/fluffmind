/** One run of code text and its colour role (a DESIGN.md `syntax` role name, or empty). */
export interface HighlightToken {
  text: string
  role: string
}

/**
 * The host's code highlighter (ADR-030 § 1: this package imports no CodeMirror): one token array
 * per line of `code`, or null when not highlighted (unknown language, a failure).
 */
export type CodeHighlight = (code: string, lang: string | null) => Promise<HighlightToken[][] | null>
