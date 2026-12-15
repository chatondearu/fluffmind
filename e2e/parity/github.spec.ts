// GitHub vaults (github.rs): the onboarding's Git remote path, the "New version available"
// banner and Settings → Vault's GitHub section, on an instance of its own whose `ssh`
// (FLUFFMIND_GIT_SSH) is a fake GitHub serving a bare repository of a temp folder: no test
// reaches the network. Not a parity item: the prototype has no screen for it (card
// rust-core-github-vault), so it skips the prototype like first-load.spec.ts.
import { spawnSync } from 'node:child_process'
import { chmodSync, mkdirSync, rmSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { expect, freePort, test } from './parity'

function git (cwd: string, ...args: string[]) {
  const run = spawnSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@t', ...args], { cwd, encoding: 'utf8' })
  if (run.status !== 0)
    throw new Error(`git ${args.join(' ')}: ${run.stderr}`)
  return run.stdout.trim()
}

/** `<root>/github/o/notes.git` (main: index.md) and an `ssh` that serves `<root>/github`. */
function fakeGithub (root: string) {
  const github = path.join(root, 'github')
  const bare = path.join(github, 'o/notes.git')
  mkdirSync(bare, { recursive: true })
  git(bare, 'init', '-q', '--bare', '-b', 'main')
  const work = path.join(root, 'work')
  git(root, 'clone', '-q', bare, work)
  writeFileSync(path.join(work, 'index.md'), '# Notes\n\nFrom GitHub.\n')
  git(work, 'add', '-A')
  git(work, 'commit', '-q', '-m', 'seed')
  git(work, 'push', '-q', 'origin', 'HEAD:main')
  const ssh = path.join(root, 'bin/ssh')
  mkdirSync(path.dirname(ssh), { recursive: true })
  // Like the Rust tests' fake: refuses a call without the pinned host keys or the key alone.
  writeFileSync(ssh, `#!/bin/sh
case " $* " in *" -o StrictHostKeyChecking=yes "*) ;; *) exit 255;; esac
case " $* " in *" -o IdentitiesOnly=yes "*) ;; *) exit 255;; esac
for a in "$@"; do last="$a"; done
cd '${github}' && exec sh -c "$last"
`)
  chmodSync(ssh, 0o755)
  return { ssh, work }
}

test('github: clone a repository, apply a new version from the banner, see it in Settings', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  const out = path.join(__dirname, '../../target/parity-github')
  // Outside `out`: test-vault.mjs empties that folder first.
  const remote = path.join(__dirname, '../../target/parity-github-remote')
  rmSync(remote, { recursive: true, force: true })
  mkdirSync(remote, { recursive: true })
  const { ssh, work } = fakeGithub(remote)
  const { startInstance } = await import('./instances.mjs')
  const { url, stop } = await startInstance({ bin, out, port: await freePort(), only: 'handbook', env: { FLUFFMIND_GIT_SSH: ssh } })
  try {
    await page.goto(`${url}/onboarding`)
    await page.getByRole('radio', { name: /^Git remote/ }).check()
    await page.getByLabel('Name', { exact: true }).fill('Notes')
    await page.getByLabel('Repository URL').fill('git@github.com:o/notes.git')
    await page.getByRole('button', { name: 'Create deploy key' }).click()
    await expect(page.getByTestId('secret')).toContainText('ssh-ed25519 ')
    await expect(page.getByText(/Allow write access/)).toBeVisible()
    await page.getByRole('button', { name: 'Load branches' }).click()
    await expect(page.getByLabel('Branch')).toHaveValue('main')
    await page.getByRole('radio', { name: 'Ask me before applying them' }).check()
    await page.getByRole('button', { name: 'Open vault' }).click()
    await expect(page).toHaveURL(/\/v\/notes/)
    await expect(page.getByRole('main').getByRole('heading', { level: 1 }).first()).toHaveText('Notes')

    // A new commit on GitHub: notify mode waits for "Apply".
    writeFileSync(path.join(work, 'later.md'), '# Later\n')
    git(work, 'add', '-A')
    git(work, 'commit', '-q', '-m', 'later')
    git(work, 'push', '-q', 'origin', 'HEAD:main')
    const checked = await page.request.post(`${url}/api/vaults/notes/git/check`, { data: {} })
    expect(checked.ok()).toBe(true)
    await page.reload()
    const banner = page.getByRole('status').filter({ hasText: 'New version available on GitHub: 1 commit' })
    await expect(banner).toBeVisible()
    await banner.getByRole('button', { name: 'Apply' }).click()
    await expect(page.getByRole('status').filter({ hasText: 'Update applied.' })).toBeVisible()
    await expect(banner).toHaveCount(0)
    await page.goto(`${url}/v/notes/n/later`)
    await expect(page.getByRole('main').getByRole('heading', { level: 1 }).first()).toHaveText('Later')

    // The GitHub panel lives in Settings → Vault's Synchronisation tab (PRD-050 B9a).
    await page.goto(`${url}/settings/vault?tab=sync`)
    const content = page.getByTestId('settings-content')
    await expect(content.getByRole('heading', { name: 'GitHub repository' })).toBeVisible()
    await expect(content).toContainText('git@github.com:o/notes.git')
    await expect(content.getByTestId('github-state')).toHaveText('Up to date')
    await expect(content.getByRole('radio', { name: 'Ask me before applying them' })).toBeChecked()
    await expect(content.getByTestId('secret')).toContainText('ssh-ed25519 ')
    await expect(content.getByRole('button', { name: 'Rotate key…' })).toBeVisible()
    await expect(content.getByTestId('github-writer')).toHaveText('Not claimed: every instance pushes')

    // ADR-034 § 5: another instance claims the branch; once this one fetches it, it commits
    // without pushing and its owner may claim the writer back from the banner.
    await content.getByRole('radio', { name: 'Apply new commits automatically' }).check()
    await expect(page.getByRole('status').filter({ hasText: 'Vault settings saved.' })).toBeVisible()
    git(work, 'fetch', '-q', 'origin')
    git(work, 'reset', '-q', '--hard', 'origin/main')
    mkdirSync(path.join(work, '.fluffmind'))
    writeFileSync(path.join(work, '.fluffmind/writer.toml'), 'instance = "other"\nlabel = "laptop-b"\nsince = "2026-12-15T10:00:00.000Z"\n')
    git(work, 'add', '-A')
    git(work, 'commit', '-q', '-m', 'claim')
    git(work, 'push', '-q', 'origin', 'HEAD:main')
    const snapshot = await page.request.post(`${url}/api/sync/snapshot?vault=notes`, { data: {} })
    expect(snapshot.ok()).toBe(true)
    await page.goto(`${url}/v/notes`)
    const stopped = page.getByRole('status').filter({ hasText: 'laptop-b writes this branch' })
    await expect(stopped).toBeVisible()
    await stopped.getByRole('button', { name: 'Claim writer' }).click()
    await page.getByRole('dialog').getByRole('button', { name: 'Claim writer' }).click()
    await expect(page.getByRole('status').filter({ hasText: 'This instance is now the writer of the branch.' })).toBeVisible()
    await expect(stopped).toHaveCount(0)
    expect(git(path.join(remote, 'github/o/notes.git'), 'show', 'main:.fluffmind/writer.toml')).not.toContain('laptop-b')
  }
  finally {
    await stop()
  }
})
