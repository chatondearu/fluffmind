import type { ResolvedLink } from './vault-types'

// The "Linked notes" rail (PRD-044 UI-5, prototype railHtml): backlinks with the line that
// links here, outgoing links once each, the local graph (depth 1).

const WIKILINK = /\[\[([^[\]|]+)(?:\|([^[\]]+))?\]\]/g

/**
 * The line of `markdown` (a backlink's body) that links to `id`, wikilinks shown as their
 * target, as the prototype does; '' when none (a link the index found elsewhere, e.g. a
 * table cell split over lines).
 */
export function backlinkContext(markdown: string, id: string, resolve: (target: string) => string | null): string {
  const body = markdown.replace(/^---\r?\n[\s\S]*?\r?\n---\r?\n?/, '')
  const line = body.split('\n').find(l => [...l.matchAll(WIKILINK)].some(m => resolve(m[1]!.trim()) === id)) ?? ''
  return line.replace(WIKILINK, (_, target: string) => target).trim()
}

/** Outgoing links once per target, in the note's order. */
export function uniqueOutgoing(links: ResolvedLink[]): ResolvedLink[] {
  const seen = new Set<string>()
  return links.filter((link) => {
    const key = link.resolvedId ?? `?${link.target.trim().toLowerCase()}`
    if (seen.has(key)) return false
    seen.add(key)
    return true
  })
}

export const LOCAL_GRAPH = { width: 276, height: 200 }

/** Neighbours on an ellipse around the note, the first one on top. */
export function localGraphLayout(ids: string[]): { id: string, x: number, y: number }[] {
  const cx = LOCAL_GRAPH.width / 2
  const cy = LOCAL_GRAPH.height / 2
  return ids.map((id, i) => {
    const a = i / Math.max(ids.length, 1) * Math.PI * 2 - Math.PI / 2
    return { id, x: Math.round(cx + Math.cos(a) * 80), y: Math.round(cy + Math.sin(a) * 70) }
  })
}
