import type { ChildProcess } from 'node:child_process'
import { spawn } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest'
import { main } from './cli.ts'
import { FluffmindClient, FluffmindHttpError } from './client.ts'
import { runCommand } from './commands.ts'

// The CLI against the Rust binary (PLAN-043 R6): every command over real HTTP. CI builds the
// binary and sets FLUFFMIND_CORE_BIN; locally `cargo build -p fluffmind-server` is enough.
const bin = process.env.FLUFFMIND_CORE_BIN || resolve(import.meta.dirname, '../../../target/debug/fluffmind')
if (process.env.FLUFFMIND_CORE_BIN && !existsSync(bin))
  throw new Error(`FLUFFMIND_CORE_BIN does not exist: ${bin}`)

async function waitForHealth(url: string): Promise<void> {
  for (let i = 0; i < 100; i++) {
    try {
      if ((await fetch(`${url}/health`)).ok)
        return
    }
    catch {
      // Not listening yet.
    }
    await new Promise(r => setTimeout(r, 100))
  }
  throw new Error(`the core did not start at ${url}`)
}

describe.skipIf(!existsSync(bin))('the CLI against the Rust core', () => {
  let root = ''
  let vault = ''
  let url = ''
  let server: ChildProcess | undefined
  let writeToken = ''
  let readToken = ''

  /** The owner's API: an open loopback instance needs no login. */
  async function owner(method: string, path: string, body: unknown): Promise<{ token?: string }> {
    const response = await fetch(`${url}${path}`, {
      method,
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body),
    })
    expect(response.status, `${method} ${path}`).toBe(200)
    return response.json()
  }

  beforeAll(async () => {
    root = mkdtempSync(join(tmpdir(), 'fluffmind-cli-core-'))
    vault = join(root, 'vault')
    mkdirSync(join(vault, 'projects'), { recursive: true })
    writeFileSync(join(vault, 'alpha.md'), '# Alpha\n\nLink to [[projects/beta]].\n')
    writeFileSync(join(vault, 'projects/beta.md'), '# Beta\n\nBacklink target.\n')
    const port = 20000 + Math.floor(Math.random() * 20000)
    url = `http://127.0.0.1:${port}`
    // A clean environment: no token or admin variables of the developer's shell.
    server = spawn(bin, ['serve', '--vault', vault, '--data-dir', join(root, 'data'), '--port', String(port)], {
      env: { PATH: process.env.PATH, HOME: root },
      stdio: 'ignore',
    })
    await waitForHealth(url)
    await owner('PATCH', '/api/vaults/default/agent', { agentEnabled: true })
    writeToken = (await owner('POST', '/api/vaults/default/agent/tokens', { name: 'cli', scope: 'write' })).token!
    readToken = (await owner('POST', '/api/vaults/default/agent/tokens', { name: 'reader', scope: 'read' })).token!
  }, 30_000)

  afterAll(() => {
    server?.kill()
    if (root)
      rmSync(root, { recursive: true, force: true })
  })

  const client = (token = writeToken) => new FluffmindClient({ url, token })

  it('whoami names the token\'s vault and scope', async () => {
    expect(await runCommand('whoami', [], client(), {})).toMatchObject({ id: 'default', scope: 'write', mcpEnabled: true })
    expect(await runCommand('whoami', [], client(readToken), {})).toMatchObject({ scope: 'read' })
  })

  it('search, read, backlinks and graph follow the vault', async () => {
    expect(await runCommand('search', ['alp'], client(), {})).toEqual([{ id: 'alpha', title: 'Alpha' }])
    expect(await runCommand('search', ['a'], client(), { limit: '1' })).toHaveLength(1)
    expect(await runCommand('read', ['projects/beta'], client(), {})).toMatchObject({
      id: 'projects/beta',
      title: 'Beta',
      content: '# Beta\n\nBacklink target.\n',
    })
    expect(await runCommand('backlinks', ['projects/beta'], client(), {})).toEqual([{ id: 'alpha', title: 'Alpha' }])
    const graph = await runCommand('graph', [], client(), {}) as { edges: unknown[] }
    expect(graph.edges).toContainEqual({ source: 'alpha', target: 'projects/beta' })
  })

  it('write and task change the files', async () => {
    const written = await runCommand('write', ['notes/hello world', '# Hello\n\n[[alpha]]\n'], client(), {}) as { contentHash: string }
    expect(written).toMatchObject({ committed: false, pushed: false })
    expect(written.contentHash).toMatch(/^[0-9a-f]{64}$/)
    expect(readFileSync(join(vault, 'notes/hello world.md'), 'utf-8')).toBe('# Hello\n\n[[alpha]]\n')
    expect(await runCommand('read', ['notes/hello world'], client(), {})).toMatchObject({ title: 'Hello' })
    expect(await runCommand('backlinks', ['alpha'], client(), {})).toEqual([{ id: 'notes/hello world', title: 'Hello' }])

    const task = await runCommand('task', ['Ship R6'], client(), {}) as { noteId: string }
    expect(task.noteId).toBe('inbox/tasks')
    expect(readFileSync(join(vault, 'inbox/tasks.md'), 'utf-8')).toContain('- [ ] Ship R6')
    await runCommand('task', ['Second'], client(), { note: 'notes/hello world' })
    expect(readFileSync(join(vault, 'notes/hello world.md'), 'utf-8')).toBe('# Hello\n\n[[alpha]]\n- [ ] Second\n')
  })

  it('a read token cannot write, a bad token gets nothing', async () => {
    await expect(runCommand('write', ['alpha', 'pwned'], client(readToken), {}))
      .rejects
      .toMatchObject({ statusCode: 403, message: expect.stringContaining('read-only') })
    await expect(runCommand('task', ['pwned'], client(readToken), {})).rejects.toBeInstanceOf(FluffmindHttpError)
    expect(readFileSync(join(vault, 'alpha.md'), 'utf-8')).toBe('# Alpha\n\nLink to [[projects/beta]].\n')
    await expect(runCommand('whoami', [], client('fm_agent_00000000_forged'), {}))
      .rejects
      .toMatchObject({ statusCode: 401, message: 'Invalid or revoked agent token' })
    await expect(runCommand('read', ['nope'], client(), {})).rejects.toMatchObject({ statusCode: 404 })
  })

  it('main maps the core\'s answers to exit codes', async () => {
    const log = vi.spyOn(console, 'log').mockImplementation(() => {})
    const error = vi.spyOn(console, 'error').mockImplementation(() => {})
    try {
      expect(await main(['whoami', '--url', url, '--token', readToken])).toBe(0)
      expect(log).toHaveBeenCalledWith(expect.stringContaining('"scope":"read"'))
      expect(await main(['write', 'alpha', 'x', '--url', url, '--token', readToken])).toBe(2)
      expect(await main(['read', 'nope', '--url', url, '--token', writeToken])).toBe(1)
      expect(error).toHaveBeenCalledWith('fluffmind: Note not found: nope')
    }
    finally {
      log.mockRestore()
      error.mockRestore()
    }
  })
})
