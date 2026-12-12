import { parseDocument } from 'yaml'

import { slugifyNoteId } from './note-document'

// "Today's note" the Foam way (PRD-044 decision 7): the vault's
// `.foam/templates/daily-note.md` when it has one (Foam template variables, the location
// from its `foam_template.filepath`), else `journal/YYYY-MM-DD.md` from the same built-in
// template Foam vaults usually have.

const BUILT_IN = '---\ntags: [journal]\n---\n# $FOAM_DATE_YEAR-$FOAM_DATE_MONTH-$FOAM_DATE_DATE\n\n- \n'
const DEFAULT_PATH = 'journal/$FOAM_DATE_YEAR-$FOAM_DATE_MONTH-$FOAM_DATE_DATE.md'
const FRONTMATTER_RE = /^---\r?\n([\s\S]*?)\r?\n---[ \t]*(?:\r?\n|$)/

export const pad = (n: number, width = 2) => String(n).padStart(width, '0')

/** ISO 8601 week number of a local date. */
export function isoWeek(date: Date): number {
  const d = new Date(Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()))
  d.setUTCDate(d.getUTCDate() + 4 - (d.getUTCDay() || 7))
  const yearStart = new Date(Date.UTC(d.getUTCFullYear(), 0, 1))
  return Math.ceil(((d.getTime() - yearStart.getTime()) / 86400000 + 1) / 7)
}

/**
 * Foam's `$FOAM_DATE_*` variables for `now` (local time, English names as Foam's defaults), and
 * the title/slug: the new note's `title`, else the date ("Today's note").
 */
export function foamVariables(now: Date, title?: string): Record<string, string> {
  const day = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`
  const name = (opts: Intl.DateTimeFormatOptions) => now.toLocaleString('en-US', opts)
  return {
    FOAM_DATE_YEAR: String(now.getFullYear()),
    FOAM_DATE_YEAR_SHORT: pad(now.getFullYear() % 100),
    FOAM_DATE_MONTH: pad(now.getMonth() + 1),
    FOAM_DATE_MONTH_NAME: name({ month: 'long' }),
    FOAM_DATE_MONTH_NAME_SHORT: name({ month: 'short' }),
    FOAM_DATE_DATE: pad(now.getDate()),
    FOAM_DATE_DAY_NAME: name({ weekday: 'long' }),
    FOAM_DATE_DAY_NAME_SHORT: name({ weekday: 'short' }),
    FOAM_DATE_HOUR: pad(now.getHours()),
    FOAM_DATE_MINUTE: pad(now.getMinutes()),
    FOAM_DATE_SECOND: pad(now.getSeconds()),
    FOAM_DATE_SECONDS_UNIX: String(Math.floor(now.getTime() / 1000)),
    FOAM_DATE_WEEK: pad(isoWeek(now)),
    FOAM_TITLE: title ?? day,
    FOAM_SLUG: title === undefined ? day : slugifyNoteId(title),
  }
}

/** `$NAME` and `${NAME}` → their value; unknown names stay as written. */
export function expandFoamVariables(text: string, vars: Record<string, string>): string {
  return text.replace(/\$\{([A-Z_]+)\}|\$([A-Z_]+)/g, (all, braced?: string, bare?: string) => vars[(braced ?? bare)!] ?? all)
}

/** A template `filepath` → a note id: vault-relative, no `.md`; null when it leaves the vault. */
function noteIdOf(filepath: string): string | null {
  const id = filepath.trim().replace(/\\/g, '/').replace(/^\.?\/+/, '').replace(/\.md$/i, '')
  const parts = id.split('/')
  return id && !parts.some(p => !p || p === '.' || p === '..') ? id : null
}

/** What "Today's note" needs from the vault API (the app's `$fetch`, or a test's `fetch`). */
export interface DailyApi {
  /** `GET /api/daily-template`: the template, or null. */
  template: () => Promise<string | null>
  /** `POST /api/notes`: creates the note; false when it already exists (409, never overwritten). */
  create: (id: string, content: string) => Promise<boolean>
}

/** "Today's note": creates it from the template unless it exists; resolves to its id. */
export async function openDailyNote(api: DailyApi, now: Date): Promise<{ id: string, created: boolean }> {
  const { id, content } = dailyNote(await api.template(), now)
  return { id, created: await api.create(id, content) }
}

/**
 * A note's content from an expanded template: its `foam_template` key (name, description,
 * filepath) is not copied, as Foam does, and a frontmatter left empty goes too. `filepath` is
 * that key's, when a string. A text without the key is returned as written.
 */
export function fromTemplate(text: string): { content: string, filepath?: string } {
  const match = FRONTMATTER_RE.exec(text)
  if (!match) return { content: text }
  const doc = parseDocument(match[1]!)
  if (!doc.has('foam_template')) return { content: text }
  const filepath = doc.getIn(['foam_template', 'filepath'])
  doc.delete('foam_template')
  const rest = doc.errors.length || !doc.contents ? match[1]!.trim() : doc.toString({ flowCollectionPadding: false }).trim()
  const kept = rest && rest !== '{}' && rest !== 'null' ? `---\n${rest}\n---\n` : ''
  return {
    content: kept + text.slice(match[0].length),
    ...(typeof filepath === 'string' ? { filepath } : {}),
  }
}

/** Today's note from the vault's daily-note template (`null`: none): its id and file content. */
export function dailyNote(template: string | null, now: Date): { id: string, content: string } {
  const vars = foamVariables(now)
  const { content, filepath } = fromTemplate(expandFoamVariables(template ?? BUILT_IN, vars))
  const fallback = noteIdOf(expandFoamVariables(DEFAULT_PATH, vars))!
  return { id: (filepath !== undefined && noteIdOf(filepath)) || fallback, content }
}
