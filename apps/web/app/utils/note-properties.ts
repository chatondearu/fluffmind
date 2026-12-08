import { parse as parseYaml } from 'yaml'

// The note page's properties (PRD-044 UI-5): frontmatter keys as rows under the title. An
// edit writes the YAML (the note's next save), as Obsidian's Properties do.

/** Keys shown as rows: every key but `icon`, which shows above the title. */
export function propertyRows(frontmatter: Record<string, unknown>): [string, unknown][] {
  return Object.entries(frontmatter).filter(([key]) => key !== 'icon')
}

/** A value as the edit field shows it: a list as `a, b`, an object as YAML flow. */
export function valueText(value: unknown): string {
  if (Array.isArray(value)) return value.map(v => (typeof v === 'object' ? JSON.stringify(v) : String(v))).join(', ')
  if (value !== null && typeof value === 'object') return JSON.stringify(value)
  return value == null ? '' : String(value)
}

/**
 * The typed text → the value written. A list stays a list (comma-separated, `tags` too);
 * otherwise a YAML scalar (`3`, `true`, `[a, b]`), and anything YAML refuses stays text.
 */
export function parseValue(key: string, text: string, previous?: unknown): unknown {
  const trimmed = text.trim()
  if (Array.isArray(previous) || key === 'tags' || key === 'aliases')
    return trimmed.split(',').map(s => s.trim()).filter(Boolean)
  try {
    const value = parseYaml(trimmed) as unknown
    return value !== null && typeof value === 'object' && !Array.isArray(value) ? trimmed : value ?? ''
  }
  catch {
    return trimmed
  }
}

/** A frontmatter with `key` set (kept in its place, or added last). */
export function withProperty(frontmatter: Record<string, unknown>, key: string, value: unknown): Record<string, unknown> {
  return { ...frontmatter, [key]: value }
}

export function withoutProperty(frontmatter: Record<string, unknown>, key: string): Record<string, unknown> {
  const { [key]: _, ...rest } = frontmatter
  return rest
}
