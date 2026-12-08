import { forceCenter, forceLink, forceManyBody, forceSimulation, type SimulationNodeDatum } from 'd3-force'

import type { GraphEdge } from './vault-types'

// The global graph (PRD-044 UI-6, prototype drawGraph): the prototype's own force layout,
// computed once before the first paint (no animation, so nothing to stop under
// prefers-reduced-motion), and the viewBox its zoom buttons change (ADR-023).

export type Point = { x: number, y: number }

/** Notes sorted by id, links once per pair (no self-link), and each note's link count. */
export function graphModel(nodeIds: string[], links: GraphEdge[]) {
  const ids = [...nodeIds].sort()
  const known = new Set(ids)
  const seen = new Set<string>()
  const edges: [string, string][] = []
  const degree: Record<string, number> = Object.fromEntries(ids.map(id => [id, 0]))
  for (const { source: a, target: b } of links) {
    const key = a < b ? `${a}\n${b}` : `${b}\n${a}`
    if (a === b || !known.has(a) || !known.has(b) || seen.has(key)) continue
    seen.add(key)
    edges.push([a, b])
    degree[a]!++
    degree[b]!++
  }
  return { ids, edges, degree }
}

/** The prototype's layout up to this many notes; above, d3-force's O(n log n) one. */
export const SMALL_GRAPH = 300

/**
 * Positions in a `w`×`h` box. Up to SMALL_GRAPH notes: the prototype's repulsion + springs +
 * gravity, 300 steps from a circle in `ids` order (same input, same picture as the prototype).
 */
export function layout(ids: string[], edges: [string, string][], w = 800, h = 600): Record<string, Point> {
  if (ids.length > SMALL_GRAPH) return largeLayout(ids, edges, w, h)
  const P: Record<string, Point> = {}
  ids.forEach((id, i) => {
    const a = i / ids.length * Math.PI * 2
    P[id] = { x: w / 2 + Math.cos(a) * w / 3, y: h / 2 + Math.sin(a) * h / 3 }
  })
  for (let it = 0; it < 300; it++) {
    const F: Record<string, Point> = {}
    for (const id of ids) F[id] = { x: 0, y: 0 }
    for (let i = 0; i < ids.length; i++) {
      for (let j = i + 1; j < ids.length; j++) {
        const a = P[ids[i]!]!
        const b = P[ids[j]!]!
        const dx = a.x - b.x
        const dy = a.y - b.y
        const d2 = dx * dx + dy * dy || 0.01
        const d = Math.sqrt(d2)
        const f = 6000 / d2
        F[ids[i]!]!.x += dx / d * f
        F[ids[i]!]!.y += dy / d * f
        F[ids[j]!]!.x -= dx / d * f
        F[ids[j]!]!.y -= dy / d * f
      }
    }
    for (const [s, t] of edges) {
      const a = P[s]!
      const b = P[t]!
      const dx = b.x - a.x
      const dy = b.y - a.y
      const d = Math.sqrt(dx * dx + dy * dy) || 0.01
      const f = (d - 110) * 0.05
      F[s]!.x += dx / d * f
      F[s]!.y += dy / d * f
      F[t]!.x -= dx / d * f
      F[t]!.y -= dy / d * f
    }
    const cool = 1 - it / 300
    for (const id of ids) {
      const f = F[id]!
      const p = P[id]!
      f.x += (w / 2 - p.x) * 0.02
      f.y += (h / 2 - p.y) * 0.02
      p.x += Math.max(-12, Math.min(12, f.x)) * cool
      p.y += Math.max(-12, Math.min(12, f.y)) * cool
    }
  }
  return P
}

/**
 * d3-force steps for `n` notes: 300 up to SMALL_GRAPH, then fewer as the vault grows, so the
 * whole layout costs about the same (~300 steps of 300 notes) and never freezes the page.
 */
export function layoutTicks(n: number): number {
  return n <= SMALL_GRAPH ? 300 : Math.ceil(300 * SMALL_GRAPH / n)
}

function largeLayout(ids: string[], edges: [string, string][], w: number, h: number): Record<string, Point> {
  const nodes: (SimulationNodeDatum & { id: string })[] = ids.map(id => ({ id }))
  const ticks = layoutTicks(ids.length)
  forceSimulation(nodes)
    .force('charge', forceManyBody().strength(-60))
    .force('link', forceLink(edges.map(([source, target]) => ({ source, target }))).id(d => (d as { id: string }).id).distance(110))
    .force('center', forceCenter(w / 2, h / 2))
    // Cool down to d3's alphaMin (0.001) in `ticks` steps instead of its default 300.
    .alphaDecay(1 - 0.001 ** (1 / ticks))
    .stop()
    .tick(ticks)
  return Object.fromEntries(nodes.map(n => [n.id, { x: n.x ?? 0, y: n.y ?? 0 }]))
}

/** The prototype's viewBox: the 800×600 box and the notes plus 80 around, cut by `zoom`. */
export function viewBox(points: Point[], zoom = 1, w = 800, h = 600): string {
  const pad = 80
  let minX = Math.min(...points.map(p => p.x), 0) - pad
  let minY = Math.min(...points.map(p => p.y), 0) - pad
  let width = Math.max(...points.map(p => p.x), w) - minX + pad
  let height = Math.max(...points.map(p => p.y), h) - minY + pad
  minX += width * (1 - 1 / zoom) / 2
  minY += height * (1 - 1 / zoom) / 2
  width /= zoom
  height /= zoom
  return `${minX} ${minY} ${width} ${height}`
}

/** Zoom out (0.8) / in (1.25) between 0.4 and 3; 0 is Fit (1). */
export function nextZoom(zoom: number, step: number): number {
  return step ? Math.max(0.4, Math.min(3, zoom * step)) : 1
}

/** What "Colour by" groups a note by: its first tag, its top folder, or nothing. */
export function colourKey(by: 'tag' | 'folder' | 'none', id: string, tags: string[]): string | null {
  if (by === 'none') return null
  if (by === 'folder') return id.includes('/') ? id.split('/')[0]! : 'root'
  return tags[0] ?? 'untagged'
}
