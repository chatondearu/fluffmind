/**
 * `link`: a web URL · `wikilink`: a note id (the toolbar, a note link block, the slash command) ·
 * `reference`: `[[` typed in a line, a note or a vault file, answered as the Markdown to write
 * (`[[target]]`, or a Markdown link to a file whose name a wikilink cannot hold) · `embed`: the
 * slash menu's `/embed`, a vault file, answered as its note-relative path.
 */
export type InlinePromptKind = 'link' | 'wikilink' | 'reference' | 'embed'

export interface InlinePromptController {
  request: (kind: InlinePromptKind) => Promise<string | null>
  confirm: (value: string | null) => void
  dispose: () => void
}

export function createInlinePromptController(
  onRequest: (kind: InlinePromptKind) => void,
): InlinePromptController {
  let resolvePending: ((value: string | null) => void) | null = null

  function settle(value: string | null) {
    const resolve = resolvePending
    resolvePending = null
    resolve?.(value)
  }

  return {
    request(kind) {
      settle(null)
      return new Promise<string | null>((resolve) => {
        resolvePending = resolve
        onRequest(kind)
      })
    },
    confirm(value) {
      settle(value)
    },
    dispose() {
      settle(null)
    },
  }
}
