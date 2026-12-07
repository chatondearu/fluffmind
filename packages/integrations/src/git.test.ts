import { mkdir, mkdtemp, readdir, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { simpleGit } from 'simple-git'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { commitAndPush, ensureWorkingCopy, GitConflictError, pullFromRemote, resetHardToRemote } from './git.ts'

describe('ensureWorkingCopy with empty remote', () => {
  const dirs: string[] = []

  afterEach(async () => {
    await Promise.all(dirs.splice(0).map(dir => rm(dir, { recursive: true, force: true })))
  })

  async function tempDir(prefix: string): Promise<string> {
    const dir = await mkdtemp(join(tmpdir(), prefix))
    dirs.push(dir)
    return dir
  }

  it('inits locally when the remote has no branches (no auto_init README)', async () => {
    const bare = await tempDir('fluff-bare-')
    const work = await tempDir('fluff-work-')
    await simpleGit().init(['--bare', '--initial-branch', 'main', bare])

    const git = await ensureWorkingCopy({
      path: work,
      remoteUrl: bare,
      branch: 'main',
    })

    expect(await git.checkIsRepo()).toBe(true)
    const remotes = await git.getRemotes(true)
    expect(remotes.some(remote => remote.name === 'origin')).toBe(true)

    await writeFile(join(work, 'welcome.md'), '# hello\n', 'utf-8')
    const result = await commitAndPush(git, {
      branch: 'main',
      message: 'Seed welcome note',
      remoteConfigured: true,
    })

    expect(result).toEqual({ committed: true, pushed: true })
  })

  it('pushes existing local history onto an empty remote without rebase conflict', async () => {
    const bare = await tempDir('fluff-bare-')
    const work = await tempDir('fluff-work-')
    await simpleGit().init(['--bare', '--initial-branch', 'main', bare])

    // Simulate vault bootstrapped before GitHub link (local welcome commit, no remote).
    const local = simpleGit(work)
    await local.init(['--initial-branch', 'main'])
    await local.addConfig('user.name', 'Fluffmind', false, 'local')
    await local.addConfig('user.email', 'fluffmind@localhost', false, 'local')
    await writeFile(join(work, 'welcome.md'), '# hello\n', 'utf-8')
    await local.add(['-A'])
    await local.commit('Seed welcome note')

    const git = await ensureWorkingCopy({
      path: work,
      remoteUrl: bare,
      branch: 'main',
    })

    await writeFile(join(work, 'a.md'), '# a\n', 'utf-8')
    const result = await commitAndPush(git, {
      branch: 'main',
      message: 'Add note',
      remoteConfigured: true,
    })

    expect(result).toEqual({ committed: true, pushed: true })
  })
})

describe('ensureWorkingCopy inside an existing work tree', () => {
  const dirs: string[] = []

  afterEach(async () => {
    vi.unstubAllEnvs()
    await Promise.all(dirs.splice(0).map(dir => rm(dir, { recursive: true, force: true })))
  })

  it.each([
    ['non-empty', true],
    ['missing', false],
  ])('never git-inits a %s <repo>/foam vault and leaves the enclosing repo alone', async (_label, withNote) => {
    // Even with the opt-in, the work-tree probe must still block a nested repo.
    vi.stubEnv('VAULT_GIT_INIT', '1')
    const repo = await mkdtemp(join(tmpdir(), 'fluff-project-'))
    dirs.push(repo)
    const project = simpleGit(repo)
    await project.init(['--initial-branch', 'main'])
    await project.addConfig('user.name', 'Owner', false, 'local')
    await project.addConfig('user.email', 'owner@example.com', false, 'local')
    await writeFile(join(repo, 'README.md'), '# project\n', 'utf-8')
    await project.add(['-A'])
    await project.commit('Initial')

    const vault = join(repo, 'foam')
    if (withNote) {
      await mkdir(vault)
      await writeFile(join(vault, 'note.md'), '# note\n', 'utf-8')
    }

    const git = await ensureWorkingCopy({ path: vault, branch: 'main' })
    expect(await readdir(vault)).not.toContain('.git')

    await writeFile(join(vault, 'edit.md'), '# edit\n', 'utf-8')
    expect(await commitAndPush(git, { branch: 'main', message: 'Update edit', remoteConfigured: false }))
      .toEqual({ committed: false, pushed: false })
    expect((await project.log()).total).toBe(1)
    expect((await project.getConfig('user.name', 'local')).value).toBe('Owner')
    await expect(resetHardToRemote(git, { branch: 'main' })).rejects.toBeInstanceOf(GitConflictError)
  })
})

describe('ensureWorkingCopy on a plain folder', () => {
  const dirs: string[] = []

  afterEach(async () => {
    vi.unstubAllEnvs()
    await Promise.all(dirs.splice(0).map(dir => rm(dir, { recursive: true, force: true })))
  })

  async function tempDir(prefix: string): Promise<string> {
    const dir = await mkdtemp(join(tmpdir(), prefix))
    dirs.push(dir)
    return dir
  }

  async function saveNote(vault: string, git: Awaited<ReturnType<typeof ensureWorkingCopy>>) {
    await writeFile(join(vault, 'edit.md'), '# edit\n', 'utf-8')
    return commitAndPush(git, { branch: 'main', message: 'Update edit', remoteConfigured: false })
  }

  it('still git-inits an empty folder', async () => {
    const vault = await tempDir('fluff-empty-')

    const git = await ensureWorkingCopy({ path: vault, branch: 'main' })

    expect(await readdir(vault)).toContain('.git')
    expect(await saveNote(vault, git)).toEqual({ committed: true, pushed: false })
  })

  it('skips Git for a non-empty plain folder without VAULT_GIT_INIT', async () => {
    const vault = await tempDir('fluff-plain-')
    await writeFile(join(vault, 'note.md'), '# note\n', 'utf-8')

    const git = await ensureWorkingCopy({ path: vault, branch: 'main' })

    expect(await saveNote(vault, git)).toEqual({ committed: false, pushed: false })
    expect(await readdir(vault)).not.toContain('.git')
    expect(await readFile(join(vault, 'edit.md'), 'utf-8')).toBe('# edit\n')
  })

  it('adopts a non-empty plain folder with VAULT_GIT_INIT=1', async () => {
    vi.stubEnv('VAULT_GIT_INIT', '1')
    const vault = await tempDir('fluff-plain-')
    await writeFile(join(vault, 'note.md'), '# note\n', 'utf-8')

    const git = await ensureWorkingCopy({ path: vault, branch: 'main' })

    expect(await readdir(vault)).toContain('.git')
    expect(await saveNote(vault, git)).toEqual({ committed: true, pushed: false })
  })

  it('fails closed when the work-tree probe errors for another reason', async () => {
    const vault = await tempDir('fluff-probe-')
    // An empty PATH makes every git spawn fail with ENOENT (missing binary).
    vi.stubEnv('PATH', await tempDir('fluff-nopath-'))

    const git = await ensureWorkingCopy({ path: vault, branch: 'main' })
    expect(await saveNote(vault, git)).toEqual({ committed: false, pushed: false })
    vi.unstubAllEnvs()

    expect(await readdir(vault)).toEqual(['edit.md'])
  })
})

describe('pullFromRemote with divergent branches', () => {
  const dirs: string[] = []

  afterEach(async () => {
    await Promise.all(dirs.splice(0).map(dir => rm(dir, { recursive: true, force: true })))
  })

  async function tempDir(prefix: string): Promise<string> {
    const dir = await mkdtemp(join(tmpdir(), prefix))
    dirs.push(dir)
    return dir
  }

  async function initIdentity(cwd: string) {
    const git = simpleGit(cwd)
    await git.addConfig('user.name', 'Fluffmind', false, 'local')
    await git.addConfig('user.email', 'fluffmind@localhost', false, 'local')
    return git
  }

  it('rebases local commits onto origin when histories diverged', async () => {
    const bare = await tempDir('fluff-pull-bare-')
    const remoteWork = await tempDir('fluff-pull-remote-')
    const localWork = await tempDir('fluff-pull-local-')
    await simpleGit().init(['--bare', '--initial-branch', 'main', bare])

    const seed = simpleGit(remoteWork)
    await seed.clone(bare, remoteWork)
    await initIdentity(remoteWork)
    await writeFile(join(remoteWork, 'shared.md'), '# base\n', 'utf-8')
    await seed.add(['-A'])
    await seed.commit('Base')
    await seed.push('origin', 'main')

    await simpleGit().clone(bare, localWork)
    await initIdentity(localWork)
    await writeFile(join(localWork, 'local.md'), '# local\n', 'utf-8')
    const local = simpleGit(localWork)
    await local.add(['-A'])
    await local.commit('Local only')

    await writeFile(join(remoteWork, 'remote.md'), '# remote\n', 'utf-8')
    await seed.add(['-A'])
    await seed.commit('Remote only')
    await seed.push('origin', 'main')

    const git = await ensureWorkingCopy({
      path: localWork,
      remoteUrl: bare,
      branch: 'main',
    })

    const result = await pullFromRemote(git, {
      branch: 'main',
      remoteConfigured: true,
    })

    expect(result.updated).toBe(true)
    expect(result.behindBefore).toBeGreaterThan(0)
    const status = await git.status()
    expect(status.behind).toBe(0)
  })

  it('throws GitConflictError when pull rebase hits a content conflict', async () => {
    const bare = await tempDir('fluff-pull-conflict-bare-')
    const remoteWork = await tempDir('fluff-pull-conflict-remote-')
    const localWork = await tempDir('fluff-pull-conflict-local-')
    await simpleGit().init(['--bare', '--initial-branch', 'main', bare])

    const seed = simpleGit(remoteWork)
    await seed.clone(bare, remoteWork)
    await initIdentity(remoteWork)
    await writeFile(join(remoteWork, 'note.md'), '# base\n', 'utf-8')
    await seed.add(['-A'])
    await seed.commit('Base')
    await seed.push('origin', 'main')

    await simpleGit().clone(bare, localWork)
    await initIdentity(localWork)
    await writeFile(join(localWork, 'note.md'), '# local edit\n', 'utf-8')
    const local = simpleGit(localWork)
    await local.add(['-A'])
    await local.commit('Local edit')

    await writeFile(join(remoteWork, 'note.md'), '# remote edit\n', 'utf-8')
    await seed.add(['-A'])
    await seed.commit('Remote edit')
    await seed.push('origin', 'main')

    const git = await ensureWorkingCopy({
      path: localWork,
      remoteUrl: bare,
      branch: 'main',
    })

    await expect(pullFromRemote(git, {
      branch: 'main',
      remoteConfigured: true,
    })).rejects.toBeInstanceOf(GitConflictError)
  })

  it('refuses to pull onto uncommitted saves even with rebase.autoStash', async () => {
    const bare = await tempDir('fluff-pull-dirty-bare-')
    const remoteWork = await tempDir('fluff-pull-dirty-remote-')
    const localWork = await tempDir('fluff-pull-dirty-local-')
    await simpleGit().init(['--bare', '--initial-branch', 'main', bare])

    const seed = simpleGit(remoteWork)
    await seed.clone(bare, remoteWork)
    await initIdentity(remoteWork)
    await writeFile(join(remoteWork, 'note.md'), '# base\n', 'utf-8')
    await seed.add(['-A'])
    await seed.commit('Base')
    await seed.push('origin', 'main')

    await simpleGit().clone(bare, localWork)
    const local = await initIdentity(localWork)
    await local.addConfig('rebase.autoStash', 'true', false, 'local')
    // A core save (PLAN-043 R1): the file changes, nothing is committed.
    await writeFile(join(localWork, 'note.md'), '# saved, not committed\n', 'utf-8')

    await writeFile(join(remoteWork, 'note.md'), '# remote edit\n', 'utf-8')
    await seed.add(['-A'])
    await seed.commit('Remote edit')
    await seed.push('origin', 'main')

    const git = await ensureWorkingCopy({ path: localWork, remoteUrl: bare, branch: 'main' })
    await expect(pullFromRemote(git, {
      branch: 'main',
      remoteConfigured: true,
    })).rejects.toBeInstanceOf(GitConflictError)
    expect(await readFile(join(localWork, 'note.md'), 'utf-8')).toBe('# saved, not committed\n')
    expect(await local.stashList()).toMatchObject({ total: 0 })
  })
})

describe('resetHardToRemote', () => {
  const dirs: string[] = []

  afterEach(async () => {
    await Promise.all(dirs.splice(0).map(dir => rm(dir, { recursive: true, force: true })))
  })

  async function tempDir(prefix: string): Promise<string> {
    const dir = await mkdtemp(join(tmpdir(), prefix))
    dirs.push(dir)
    return dir
  }

  async function initIdentity(cwd: string) {
    const git = simpleGit(cwd)
    await git.addConfig('user.name', 'Fluffmind', false, 'local')
    await git.addConfig('user.email', 'fluffmind@localhost', false, 'local')
    return git
  }

  it('resetHardToRemote discards local commits and matches origin', async () => {
    const bare = await tempDir('fluff-reset-bare-')
    const remoteWork = await tempDir('fluff-reset-remote-')
    const localWork = await tempDir('fluff-reset-local-')
    await simpleGit().init(['--bare', '--initial-branch', 'main', bare])

    const seedGit = await ensureWorkingCopy({ path: remoteWork, remoteUrl: bare, branch: 'main' })
    await writeFile(join(remoteWork, 'remote.md'), '# remote\n', 'utf-8')
    await commitAndPush(seedGit, { branch: 'main', message: 'Remote', remoteConfigured: true })

    await simpleGit().clone(bare, localWork)
    await initIdentity(localWork)
    await writeFile(join(localWork, 'local-only.md'), '# keep?\n', 'utf-8')
    const local = simpleGit(localWork)
    await local.add(['-A'])
    await local.commit('Local only')

    const git = await ensureWorkingCopy({ path: localWork, remoteUrl: bare, branch: 'main' })
    await resetHardToRemote(git, { branch: 'main' })

    const files = await readdir(localWork)
    expect(files).toContain('remote.md')
    expect(files).not.toContain('local-only.md')
  })
})