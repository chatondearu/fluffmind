/** One run of code text and its colour role (a DESIGN.md `syntax` role name, or empty). */
export interface HighlightToken {
  text: string
  role: string
}

export type SyntaxRole = 'heading' | 'link' | 'code' | 'quote' | 'lang' | 'key' | 'string' | 'number' | 'keyword' | 'comment' | 'function' | 'type' | 'url' | 'mark' | 'list'

// A type, not an interface: Vue's `:style` (CSSProperties) needs its implicit index signature.
export type RoleStyle = { color: string, fontWeight?: string, fontStyle?: string }

/**
 * DESIGN.md `syntax`: each role's look, `--fm-*` variables only. The one copy: the code block
 * styles its tokens with it, the app's source view (`utils/source-view/syntax.ts`) its theme.
 */
export const ROLE_STYLE: Record<SyntaxRole, RoleStyle> = {
  heading: { color: 'var(--fm-primary)', fontWeight: '600' },
  link: { color: 'var(--fm-link-pressed)' },
  code: { color: 'var(--fm-tag-red-fg)' },
  quote: { color: 'var(--fm-slate)' },
  lang: { color: 'var(--fm-tag-blue-fg)' },
  key: { color: 'var(--fm-tag-orange-fg)' },
  string: { color: 'var(--fm-tag-green-fg)' },
  number: { color: 'var(--fm-tag-orange-fg)' },
  keyword: { color: 'var(--fm-tag-purple-fg)' },
  comment: { color: 'var(--fm-slate)', fontStyle: 'italic' },
  function: { color: 'var(--fm-tag-blue-fg)' },
  type: { color: 'var(--fm-tag-yellow-fg)' },
  url: { color: 'var(--fm-slate)' },
  mark: { color: 'var(--fm-slate)', fontWeight: '400' },
  list: { color: 'var(--fm-primary)' },
}

/**
 * The host's code highlighter (ADR-030 § 1: this package imports no CodeMirror): one token array
 * per line of `code`, or null when not highlighted (unknown language, a failure).
 */
export type CodeHighlight = (code: string, lang: string | null) => Promise<HighlightToken[][] | null>
