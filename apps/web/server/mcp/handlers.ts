import type { GraphData, NoteSummary, ResolvedLink } from '../vault/index'
import { getGraph, searchIndex } from '../vault/index'
import { coreBacklinks, coreRequest, isCoreEnabled } from '../vault/core'
import { readNote } from '../vault/reader'
import { getVaultIndex, invalidateVaultIndex } from '../vault/service'
import { ContentRootViolationError } from '../vault/content-roots'
import { writeToWorkspace, GitConflictError, InvalidNoteIdError } from '../vault/write'
import { getWorkspaceIdentity } from '../utils/mcp-tokens'
import { resolveWorkspaceConfig } from '../vault/workspace'
import type { McpContext } from './context'

export class McpForbiddenError extends Error {
  constructor(message: string) {
    super(message)
    this.name = 'McpForbiddenError'
  }
}

export interface SearchNotesResult {
  id: string
  title: string
}

export interface ReadNoteResult {
  id: string
  title: string
  frontmatter: Record<string, unknown>
  content: string
}

export interface WriteNoteResult {
  committed: boolean
  pushed: boolean
}

export interface ListBacklinksResult {
  id: string
  title: string
}

export interface CreateTaskResult {
  noteId: string
  content: string
}

export interface GetWorkspaceResult {
  id: string
  name: string
  slug: string
  scope: McpContext['scope']
  mcpEnabled: boolean
  contentRoots: string[]
}

function toTextPayload(value: unknown): { content: [{ type: 'text', text: string }] } {
  return {
    content: [{ type: 'text', text: JSON.stringify(value, null, 2) }],
  }
}

export function toolError(message: string): { content: [{ type: 'text', text: string }], isError: true } {
  return { content: [{ type: 'text', text: message }], isError: true }
}

function assertWriteScope(ctx: McpContext): void {
  if (ctx.scope !== 'write') {
    throw new McpForbiddenError('This MCP token is read-only. Create a write-scoped token to modify notes.')
  }
}

/** Case-insensitive search on note id and title. */
export async function searchNotes(
  query: string,
  limit = 20,
  workspaceId = 'default',
): Promise<SearchNotesResult[]> {
  if (!query.trim()) return []
  if (isCoreEnabled()) {
    const params = new URLSearchParams({ q: query, limit: String(Math.trunc(limit)) })
    return coreRequest<SearchNotesResult[]>('GET', workspaceId, `search?${params}`)
  }
  return searchIndex(await getVaultIndex(workspaceId), query, limit)
}

/** Read a note's markdown body and metadata. */
export async function readNoteById(id: string, workspaceId = 'default'): Promise<ReadNoteResult | null> {
  const index = await getVaultIndex(workspaceId)
  const note = await readNote(index, id)
  if (!note) return null
  return {
    id: note.id,
    title: note.title,
    frontmatter: note.frontmatter,
    content: note.content,
  }
}

/** Create or update a note through the single write path. */
export async function writeNoteContent(
  ctx: McpContext,
  id: string,
  content: string,
): Promise<WriteNoteResult> {
  assertWriteScope(ctx)
  return writeToWorkspace(ctx.workspaceId, id, content)
}

/** List notes that link to the given note id. */
export async function listBacklinks(id: string, workspaceId = 'default'): Promise<ListBacklinksResult[]> {
  if (isCoreEnabled()) {
    const backlinks = await coreBacklinks(workspaceId, id)
    return (backlinks ?? []).map(note => ({ id: note.id, title: note.title }))
  }
  const index = await getVaultIndex(workspaceId)
  if (!index.notes.has(id)) return []

  return (index.backlinks.get(id) ?? [])
    .map((backlinkId) => index.notes.get(backlinkId))
    .filter((note): note is NoteSummary => note != null)
    .map((note) => ({ id: note.id, title: note.title }))
    .sort((a, b) => a.title.localeCompare(b.title))
}

/** Return the vault wikilink graph. */
export async function getVaultGraph(workspaceId = 'default'): Promise<GraphData> {
  if (isCoreEnabled()) return coreRequest<GraphData>('GET', workspaceId, 'graph')
  const index = await getVaultIndex(workspaceId)
  return getGraph(index)
}

/** Append an unchecked task line to a note (creates inbox/tasks when missing). */
export async function createTask(
  ctx: McpContext,
  text: string,
  noteId = 'inbox/tasks',
): Promise<CreateTaskResult> {
  assertWriteScope(ctx)

  const trimmed = text.trim()
  if (!trimmed) {
    throw new Error('Task text is required.')
  }

  const index = await getVaultIndex(ctx.workspaceId)
  const existing = await readNote(index, noteId)
  const taskLine = `- [ ] ${trimmed}`

  const content = existing
    ? `${existing.content.trimEnd()}\n${taskLine}\n`
    : `# Tasks\n\n${taskLine}\n`

  await writeToWorkspace(ctx.workspaceId, noteId, content)
  return { noteId, content }
}

/** Confirm which workspace and scope this MCP connection is bound to. */
export async function getWorkspaceInfo(ctx: McpContext): Promise<GetWorkspaceResult> {
  const [identity, config] = await Promise.all([
    getWorkspaceIdentity(ctx.workspaceId),
    resolveWorkspaceConfig(ctx.workspaceId),
  ])
  return {
    id: ctx.workspaceId,
    name: identity?.name ?? ctx.workspaceId,
    slug: identity?.slug ?? ctx.workspaceId,
    scope: ctx.scope,
    mcpEnabled: true,
    contentRoots: config.contentRoots,
  }
}

export function formatHandlerError(error: unknown): ReturnType<typeof toolError> {
  if (error instanceof McpForbiddenError) {
    return toolError(error.message)
  }
  if (error instanceof GitConflictError) {
    return toolError(`Git conflict: ${error.message}`)
  }
  if (error instanceof InvalidNoteIdError) {
    return toolError(error.message)
  }
  if (error instanceof ContentRootViolationError) {
    return toolError('Content root violation')
  }
  if (error instanceof Error) {
    return toolError(error.message)
  }
  return toolError('Unexpected error.')
}

export { toTextPayload, type ResolvedLink, invalidateVaultIndex }
