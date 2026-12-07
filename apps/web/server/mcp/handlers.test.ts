import { mkdir, mkdtemp, writeFile } from 'node:fs/promises'
import { createServer, type Server } from 'node:http'
import type { AddressInfo } from 'node:net'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'

import { ContentRootViolationError } from '../vault/content-roots'
import { invalidateVaultIndex } from '../vault/service'
import { DEFAULT_MCP_WORKSPACE_ID } from './context'
import {
  createTask,
  formatHandlerError,
  getVaultGraph,
  getWorkspaceInfo,
  listBacklinks,
  readNoteById,
  searchNotes,
  writeNoteContent,
} from './handlers'

vi.mock('../utils/mcp-tokens', () => ({
  getWorkspaceIdentity: vi.fn().mockResolvedValue(null),
}))

const ctx = { workspaceId: DEFAULT_MCP_WORKSPACE_ID, scope: 'write' as const }
let vaultPath = ''
let previousVaultPath: string | undefined

async function writeVaultNote(relativePath: string, content: string) {
  const filePath = join(vaultPath, relativePath)
  await mkdir(dirname(filePath), { recursive: true })
  await writeFile(filePath, content, 'utf-8')
}

beforeEach(async () => {
  previousVaultPath = process.env.VAULT_PATH
  vaultPath = await mkdtemp(join(tmpdir(), 'fluffmind-mcp-'))
  process.env.VAULT_PATH = vaultPath
  invalidateVaultIndex()

  await writeVaultNote('alpha.md', '# Alpha\n\nLink to [[beta]].\n')
  await writeVaultNote('beta.md', '# Beta\n\nBacklink target.\n')
  invalidateVaultIndex()
})

afterEach(() => {
  if (previousVaultPath === undefined) {
    delete process.env.VAULT_PATH
  } else {
    process.env.VAULT_PATH = previousVaultPath
  }
  invalidateVaultIndex()
})

describe('mcp handlers', () => {
  it('search_notes matches title and id', async () => {
    const results = await searchNotes('alpha')
    expect(results).toEqual([{ id: 'alpha', title: 'Alpha' }])
  })

  it('read_note returns markdown content', async () => {
    const note = await readNoteById('beta')
    expect(note?.title).toBe('Beta')
    expect(note?.content).toContain('Backlink target.')
  })

  it('list_backlinks resolves wikilinks', async () => {
    const backlinks = await listBacklinks('beta')
    expect(backlinks).toEqual([{ id: 'alpha', title: 'Alpha' }])
  })

  it('get_graph returns nodes and edges', async () => {
    const graph = await getVaultGraph()
    expect(graph.nodes.map((node) => node.id).sort()).toEqual(['alpha', 'beta'])
    expect(graph.edges).toEqual([{ source: 'alpha', target: 'beta' }])
  })

  it('write_note persists content', async () => {
    await writeNoteContent(ctx, 'gamma', '# Gamma\n\nCreated via MCP.\n')
    invalidateVaultIndex()
    const note = await readNoteById('gamma')
    expect(note?.content).toContain('Created via MCP.')
  })

  it('write_note rejects read-only scope', async () => {
    await expect(
      writeNoteContent(
        { workspaceId: DEFAULT_MCP_WORKSPACE_ID, scope: 'read' },
        'gamma',
        '# nope\n',
      ),
    ).rejects.toThrow(/read-only/i)
  })

  it('formats content root violations as a stable tool error', () => {
    expect(formatHandlerError(new ContentRootViolationError('outside foam'))).toEqual({
      content: [{ type: 'text', text: 'Content root violation' }],
      isError: true,
    })
  })

  it('create_task appends checkbox to default inbox note', async () => {
    await createTask(ctx, 'Ship MCP')
    invalidateVaultIndex()
    const note = await readNoteById('inbox/tasks')
    expect(note?.content).toContain('- [ ] Ship MCP')
  })

  it('get_workspace returns identity, scope, and contentRoots', async () => {
    const workspace = await getWorkspaceInfo(ctx)
    expect(workspace).toEqual({
      id: DEFAULT_MCP_WORKSPACE_ID,
      name: DEFAULT_MCP_WORKSPACE_ID,
      slug: DEFAULT_MCP_WORKSPACE_ID,
      scope: 'write',
      mcpEnabled: true,
      contentRoots: [],
    })
  })
})

describe('mcp read handlers through the Rust core (FLUFFMIND_CORE_URL)', () => {
  let server: Server
  let seen: string[]
  let replies: Record<string, { status: number, body: unknown }>

  beforeAll(async () => {
    server = createServer((req, res) => {
      seen.push(req.url!)
      const reply = replies[req.url!] ?? { status: 404, body: { error: 'Note not found' } }
      res.writeHead(reply.status, { 'content-type': 'application/json' })
      res.end(JSON.stringify(reply.body))
    })
    await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve))
  })

  afterAll(() => new Promise<void>(resolve => server.close(() => resolve())))

  beforeEach(() => {
    seen = []
    replies = {}
    vi.stubEnv('FLUFFMIND_CORE_URL', `http://127.0.0.1:${(server.address() as AddressInfo).port}`)
  })

  afterEach(() => {
    vi.unstubAllEnvs()
  })

  it('graph, search and backlinks come from the core, not the local index', async () => {
    const graph = { nodes: [{ id: 'core-only', title: 'Core' }], edges: [] }
    replies['/core/v1/vaults/ws-1/graph'] = { status: 200, body: graph }
    replies['/core/v1/vaults/ws-1/search?q=a+b&limit=5'] = { status: 200, body: [{ id: 'a b', title: 'A B' }] }
    replies['/core/v1/vaults/ws-1/notes/dir/b%20c'] = {
      status: 200,
      body: { note: {}, links: [], backlinks: [{ id: 'alpha', title: 'Alpha', frontmatter: { tags: ['x'] } }] },
    }

    expect(await getVaultGraph('ws-1')).toEqual(graph)
    expect(await searchNotes('a b', 5.7, 'ws-1')).toEqual([{ id: 'a b', title: 'A B' }])
    expect(await listBacklinks('dir/b c', 'ws-1')).toEqual([{ id: 'alpha', title: 'Alpha' }])
    // A note the core does not index has no backlinks, as without the core.
    expect(await listBacklinks('missing', 'ws-1')).toEqual([])
    // A blank query never reaches the core.
    expect(await searchNotes('  ', 20, 'ws-1')).toEqual([])
    expect(seen).toEqual([
      '/core/v1/vaults/ws-1/graph',
      '/core/v1/vaults/ws-1/search?q=a+b&limit=5',
      '/core/v1/vaults/ws-1/notes/dir/b%20c',
      '/core/v1/vaults/ws-1/notes/missing',
    ])
  })

  it('a core failure is an error, not an empty answer', async () => {
    replies['/core/v1/vaults/ws-1/notes/a'] = { status: 500, body: { error: 'boom' } }
    await expect(listBacklinks('a', 'ws-1')).rejects.toMatchObject({ name: 'CoreHttpError', status: 500 })
    await expect(getVaultGraph('ws-1')).rejects.toMatchObject({ name: 'CoreHttpError', status: 404 })
  })
})
