/** Obsidian callouts (`> [!note] Title`): the header line, the types and how they look. */

export type CalloutFold = '' | '+' | '-'

export interface CalloutHead {
  /** The type as written (`note`, `NOTE`, `tldr`, a custom one…). */
  kind: string
  fold: CalloutFold
  /** The title's Markdown as written ('' when none). */
  title: string
}

const HEAD_RE = /^\[!([\w-]+)\]([+-]?)(?:[ \t]+(.*?))?[ \t]*$/

/** The callout header in the first line of a quote's text, or null when it is not one. */
export function parseCalloutHead(line: string): CalloutHead | null {
  const m = HEAD_RE.exec(line.replace(/\r$/, ''))
  return m ? { kind: m[1]!, fold: m[2] as CalloutFold, title: m[3] ?? '' } : null
}

/** `[!kind]fold title`: the header line without its `>` marker. */
export function calloutHeadMarkdown(head: CalloutHead): string {
  return `[!${head.kind}]${head.fold}${head.title ? ` ${head.title}` : ''}`
}

/** Obsidian's types, each with its aliases and its tag tint (DESIGN.md `tags`). */
export const CALLOUT_TYPES = {
  note: { color: 'blue', aliases: [] },
  abstract: { color: 'blue', aliases: ['summary', 'tldr'] },
  info: { color: 'blue', aliases: [] },
  todo: { color: 'blue', aliases: [] },
  tip: { color: 'green', aliases: ['hint', 'important'] },
  success: { color: 'green', aliases: ['check', 'done'] },
  question: { color: 'yellow', aliases: ['help', 'faq'] },
  warning: { color: 'orange', aliases: ['caution', 'attention'] },
  failure: { color: 'red', aliases: ['fail', 'missing'] },
  danger: { color: 'red', aliases: ['error'] },
  bug: { color: 'red', aliases: [] },
  example: { color: 'purple', aliases: [] },
  quote: { color: 'gray', aliases: ['cite'] },
} as const satisfies Record<string, { color: string, aliases: string[] }>

export type CalloutType = keyof typeof CALLOUT_TYPES

/** The Obsidian type a written kind stands for, case-insensitive; an unknown kind looks like a note. */
export function calloutType(kind: string): CalloutType {
  const k = kind.toLowerCase()
  for (const [type, { aliases }] of Object.entries(CALLOUT_TYPES)) {
    if (type === k || (aliases as readonly string[]).includes(k)) return type as CalloutType
  }
  return 'note'
}

export function calloutColor(kind: string): string {
  return CALLOUT_TYPES[calloutType(kind)].color
}
