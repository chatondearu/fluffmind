import type { AddressInfo } from 'node:net'
import { createServer, type Server } from 'node:http'
import { access, mkdtemp, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'

const mocks = vi.hoisted(() => ({
  ensureWorkingCopy: vi.fn(),
  commitAndPush: vi.fn(),
  resolveWorkspaceConfig: vi.fn(),
  resolveWorkspaceGitNetwork: vi.fn(),
  invalidateVaultIndex: vi.fn(),
  publishVaultInvalidate: vi.fn(),
  withWorkspaceLock: vi.fn(async (_id: string, run: () => Promise<unknown>) => run()),
}))

vi.mock('@fluffmind/integrations', () => ({
  ensureWorkingCopy: mocks.ensureWorkingCopy,
  commitAndPush: mocks.commitAndPush,
  GitConflictError: class GitConflictError extends Error {
    name = 'GitConflictError'
  },
}))
vi.mock('./workspace', () => ({
  resolveWorkspaceConfig: mocks.resolveWorkspaceConfig,
  resolveWorkspaceGitNetwork: mocks.resolveWorkspaceGitNetwork,
}))
vi.mock('./service', () => ({ invalidateVaultIndex: mocks.invalidateVaultIndex }))
vi.mock('./vault-invalidate', () => ({ publishVaultInvalidate: mocks.publishVaultInvalidate }))
vi.mock('./lock', () => ({
  withWorkspaceLock: mocks.withWorkspaceLock,
  WorkspaceLockTimeoutError: class WorkspaceLockTimeoutError extends Error {
    name = 'WorkspaceLockTimeoutError'
  },
}))
vi.mock('./content-roots', () => ({ assertWithinContentRoots: () => undefined }))

const { writeToWorkspace } = await import('./write')
const { createVaultFolder } = await import('./folders')
const { deleteNoteFromWorkspace, deleteVaultFolder, renameNoteInWorkspace, renameVaultFolder } = await import('./mutations')
const { CoreHttpError } = await import('./core')

type Seen = { method?: string, url?: string, auth?: string, type?: string, body: unknown }

describe('vault mutations through the Rust core (FLUFFMIND_CORE_URL)', () => {
  let server: Server
  let seen: Seen[]
  let reply: { status: number, body: unknown }
  let vaultPath: string

  beforeAll(async () => {
    server = createServer((req, res) => {
      let raw = ''
      req.on('data', (chunk) => { raw += chunk })
      req.on('end', () => {
        seen.push({
          method: req.method,
          url: req.url,
          auth: req.headers.authorization,
          type: req.headers['content-type'],
          body: raw ? JSON.parse(raw) : undefined,
        })
        res.writeHead(reply.status, { 'content-type': 'application/json' })
        res.end(JSON.stringify(reply.body))
      })
    })
    await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve))
  })

  afterAll(() => new Promise<void>(resolve => server.close(() => resolve())))

  beforeEach(async () => {
    seen = []
    reply = { status: 200, body: {} }
    vaultPath = await mkdtemp(join(tmpdir(), 'fluffmind-core-'))
    // git-live on purpose: the core path must skip Git regardless of sync mode.
    mocks.resolveWorkspaceConfig.mockResolvedValue({ path: vaultPath, branch: 'main', contentRoots: [], syncMode: 'git-live' })
    vi.stubEnv('FLUFFMIND_CORE_URL', `http://127.0.0.1:${(server.address() as AddressInfo).port}/`)
    vi.stubEnv('FLUFFMIND_CORE_TOKEN', 'core-secret')
  })

  afterEach(async () => {
    vi.unstubAllEnvs()
    vi.clearAllMocks()
    await rm(vaultPath, { recursive: true, force: true })
  })

  it('a save goes to the core and makes no Git call', async () => {
    const result = await writeToWorkspace('default', 'daily/a b', 'Hello\n')

    expect(result).toMatchObject({ committed: false, pushed: false })
    expect(seen).toEqual([{
      method: 'PUT',
      url: '/core/v1/vaults/default/notes/daily/a%20b',
      auth: 'Bearer core-secret',
      type: 'application/json',
      body: { content: 'Hello\n' },
    }])
    // Node itself wrote nothing: the core owns the file.
    await expect(access(join(vaultPath, 'daily'))).rejects.toMatchObject({ code: 'ENOENT' })
    expect(mocks.ensureWorkingCopy).not.toHaveBeenCalled()
    expect(mocks.commitAndPush).not.toHaveBeenCalled()
    expect(mocks.invalidateVaultIndex).toHaveBeenCalledWith('default')
    expect(mocks.publishVaultInvalidate).toHaveBeenCalledWith('default', { reason: 'note-write', noteId: 'daily/a b' })
  })

  it('note and folder mutations map to core routes, without Git', async () => {
    await deleteNoteFromWorkspace('ws-1', 'a')
    await renameNoteInWorkspace('ws-1', 'a', 'dir/b')
    await createVaultFolder('ws-1', 'projects/alpha')
    await renameVaultFolder('ws-1', 'projects', 'archive')
    await deleteVaultFolder('ws-1', 'archive', true)
    await deleteVaultFolder('ws-1', 'empty')

    expect(seen.map(s => [s.method, s.url, s.body])).toEqual([
      ['DELETE', '/core/v1/vaults/ws-1/notes/a', undefined],
      ['PATCH', '/core/v1/vaults/ws-1/notes/a', { newId: 'dir/b' }],
      ['POST', '/core/v1/vaults/ws-1/folders', { path: 'projects/alpha' }],
      ['PATCH', '/core/v1/vaults/ws-1/folders/projects', { newPath: 'archive' }],
      ['DELETE', '/core/v1/vaults/ws-1/folders/archive?recursive=1', undefined],
      ['DELETE', '/core/v1/vaults/ws-1/folders/empty', undefined],
    ])
    expect(mocks.commitAndPush).not.toHaveBeenCalled()
    expect(mocks.invalidateVaultIndex).toHaveBeenCalledTimes(6)
  })

  it('a core rejection surfaces as CoreHttpError with its status and message', async () => {
    reply = { status: 409, body: { error: 'Folder is not empty' } }
    await expect(deleteVaultFolder('ws-1', 'full')).rejects.toEqual(new CoreHttpError(409, 'Folder is not empty'))
    expect(mocks.invalidateVaultIndex).not.toHaveBeenCalled()
  })

  it('an unreachable core is a 502, not a silent local write', async () => {
    vi.stubEnv('FLUFFMIND_CORE_URL', 'http://127.0.0.1:1')
    await expect(writeToWorkspace('default', 'x', 'y')).rejects.toMatchObject({ name: 'CoreHttpError', status: 502 })
    await expect(access(join(vaultPath, 'x.md'))).rejects.toMatchObject({ code: 'ENOENT' })
  })
})
