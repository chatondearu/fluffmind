// Shapes of the core's vault answers (`GET /api/notes`, `/api/notes/:id`, `/api/graph`).

export interface NoteSummary {
  /** Relative path from the vault root, no extension, POSIX separators — e.g. "projets/index". */
  id: string
  title: string
  frontmatter: Record<string, unknown>
  /** `#tags` written in the body, in reading order (`GET /api/notes` only; absent from an older server). */
  tags?: string[]
}

export interface ResolvedLink {
  target: string
  alias?: string
  /** Note id if the target resolved to a real note, null for a dead link. */
  resolvedId: string | null
}

export interface GraphNode {
  id: string
  title: string
}

export interface GraphEdge {
  source: string
  target: string
}

export interface GraphData {
  nodes: GraphNode[]
  edges: GraphEdge[]
}
