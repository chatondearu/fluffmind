// "New note from template" (PRD-049): the picker's rows and the variables of a picked
// template, both spellings: Obsidian's `{{…}}` and Foam's `$FOAM_…`.

import { type Document, isMap, isSeq } from 'yaml'

import { foamVariables, isoWeek, pad } from './daily-note'

/** A template as the picker shows it: its file name without `.md` (D8), and its path. */
export interface Template { path: string, name: string }

/** `GET /api/vaults/{vault}/templates/files` → the picker's rows, sorted by file name. */
export function templatesOf(files: { path: string }[]): Template[] {
  return files
    .map(({ path }) => ({ path, name: path.slice(path.lastIndexOf('/') + 1).replace(/\.md$/i, '') }))
    .sort((a, b) => a.name.localeCompare(b.name) || a.path.localeCompare(b.path))
}

export interface TemplateContext {
  title: string
  now: Date
  /** The app locale: month and day names of the Obsidian formats (A5). */
  locale: string
}

// Longest token first where one starts another.
const FORMAT_RE = /\[([^\]]*)\]|YYYY|YY|MMMM|MMM|MM|M|DD|Do|D|dddd|ddd|HH|H|hh|h|mm|ss|A|a|WW|W|X/g

function ordinal(day: number, locale: string): string {
  if (locale.startsWith('fr')) return day === 1 ? '1er' : String(day)
  const suffix = day % 100 >= 11 && day % 100 <= 13 ? 'th' : ['th', 'st', 'nd', 'rd'][day % 10] ?? 'th'
  return `${day}${suffix}`
}

/** A moment-style format, as Obsidian's `{{date:FORMAT}}`; `[text]` is literal. */
function formatDate(format: string, now: Date, locale: string): string {
  const hour = now.getHours()
  const name = (opts: Intl.DateTimeFormatOptions) => now.toLocaleString(locale, opts)
  const tokens: Record<string, () => string | number> = {
    YYYY: () => now.getFullYear(),
    YY: () => pad(now.getFullYear() % 100),
    MMMM: () => name({ month: 'long' }),
    MMM: () => name({ month: 'short' }),
    MM: () => pad(now.getMonth() + 1),
    M: () => now.getMonth() + 1,
    DD: () => pad(now.getDate()),
    Do: () => ordinal(now.getDate(), locale),
    D: () => now.getDate(),
    dddd: () => name({ weekday: 'long' }),
    ddd: () => name({ weekday: 'short' }),
    HH: () => pad(hour),
    H: () => hour,
    hh: () => pad(hour % 12 || 12),
    h: () => hour % 12 || 12,
    mm: () => pad(now.getMinutes()),
    ss: () => pad(now.getSeconds()),
    A: () => hour < 12 ? 'AM' : 'PM',
    a: () => hour < 12 ? 'am' : 'pm',
    WW: () => pad(isoWeek(now)),
    W: () => isoWeek(now),
    X: () => Math.floor(now.getTime() / 1000),
  }
  return format.replace(FORMAT_RE, (token, literal?: string) => literal ?? String(tokens[token]!()))
}

// `{{title|date|time[:FORMAT]}}` · `${1}`, `${1:default}` (a default may hold `{{…}}` or
// `${NAME}`), `$1` · `${NAME}`, `$NAME`.
const VARIABLE_RE = /\{\{(title|date|time)(?::([^{}\r\n]*))?\}\}|\$\{\d+(?::([^{}]*(?:(?:\{\{[^{}]*\}\}|\$\{[A-Z_]+\})[^{}]*)*))?\}|\$\d+|\$\{([A-Z_]+)\}|\$([A-Z_]+)/g

/**
 * The template's text with its variables filled, frontmatter included; unknown names stay as
 * written. One pass: a value is never expanded again. A Foam tabstop (`$1`, `${1:default}`)
 * becomes its default, or nothing.
 */
export function expandTemplate(text: string, context: TemplateContext): string {
  const { title, now, locale } = context
  const foam: Record<string, string> = { ...foamVariables(now, title), FOAM_SELECTED_TEXT: '' }
  return text.replace(VARIABLE_RE, (all: string, obsidian?: string, format?: string, fallback?: string, braced?: string, bare?: string) => {
    if (obsidian === 'title') return title
    if (obsidian) return formatDate(format || (obsidian === 'date' ? 'YYYY-MM-DD' : 'HH:mm'), now, locale)
    const name = braced ?? bare
    if (name) return foam[name] ?? all
    return fallback ? expandTemplate(fallback, context) : ''
  })
}

/**
 * `/template` into a note that has a title (PRD-049 D14): the body without its first line when
 * that line is a `# ` heading, nor the blank lines after it.
 */
export function withoutTitleHeading(body: string): string {
  const lines = body.split('\n')
  let i = 0
  while (i < lines.length && !lines[i]!.trim()) i++
  if (!lines[i]?.startsWith('# ')) return body
  i++
  while (i < lines.length - 1 && !lines[i]!.trim()) i++
  return lines.slice(i).join('\n')
}

const sameItem = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b)

/**
 * `/template` (PRD-049 D2, D3): the template's frontmatter merged into the note's, in place.
 * A key the note lacks is added after its keys, in the template's order; on a clash the
 * template's value wins, but a note's `title` stays (a note without one takes the template's,
 * D13) and two lists become the note's items then the template's new ones;
 * `foam_template` is never copied. The note's other nodes are left as they are (comments,
 * quoting, order). A template whose frontmatter is no mapping adds nothing.
 */
export function mergeFrontmatter(note: Document, template: Document): Document {
  const data: unknown = template.toJS()
  if (!data || typeof data !== 'object' || Array.isArray(data)) return note
  if (!isMap(note.contents)) note.contents = note.createNode({})
  const into = note.contents
  const current = (note.toJS() ?? {}) as Record<string, unknown>
  for (const [key, value] of Object.entries(data)) {
    if (key === 'foam_template' || (key === 'title' && into.has('title'))) continue
    const mine = into.get(key, true)
    const had = current[key]
    if (into.has(key) && sameItem(had, value)) continue
    if (isSeq(mine) && Array.isArray(had) && Array.isArray(value)) {
      for (const item of value) {
        if (had.some(old => sameItem(old, item))) continue
        had.push(item)
        mine.items.push(note.createNode(item))
      }
    }
    else {
      into.set(key, note.createNode(value))
    }
  }
  return note
}

/**
 * The Undo of `/template`: each key the merge changed goes back to its value `before` (or
 * away), unless it was edited since (`current` no longer holds the merged value).
 */
export function undoMerge(current: Record<string, unknown>, before: Record<string, unknown>, after: Record<string, unknown>): Record<string, unknown> {
  const undone = new Set(Object.keys(after).filter(key => !sameItem(after[key], before[key]) && sameItem(current[key], after[key])))
  return Object.fromEntries(Object.entries(current).flatMap(([key, value]): [string, unknown][] =>
    !undone.has(key) ? [[key, value]] : key in before ? [[key, before[key]]] : []))
}
