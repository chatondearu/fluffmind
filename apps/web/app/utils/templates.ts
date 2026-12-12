// "New note from template" (PRD-049): the picker's rows and the variables of a picked
// template, both spellings: Obsidian's `{{…}}` and Foam's `$FOAM_…`.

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
