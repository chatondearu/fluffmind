// Guard tests of the `mapped-folder` PR check (card agents-9): git fixtures and a stubbed events
// API. Run: node --test scripts/check-mapped-folder.test.mjs
import assert from 'node:assert/strict'
import { execFile, execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'
import { promisify } from 'node:util'
import { check, LABEL, mappedFolder } from './check-mapped-folder.mjs'

const SCRIPT = fileURLToPath(new URL('./check-mapped-folder.mjs', import.meta.url))
const MAPPING = 'vault = "fluffmind"\nfolder = "foam"\n'

/** A repo whose `main` holds `base`, and a `pr` branch from it with one commit per step. */
function fixture(base, steps = [], { baseAfter } = {}) {
  const dir = mkdtempSync(join(tmpdir(), 'mapped-folder-'))
  const git = (...args) => execFileSync('git', args, { cwd: dir, encoding: 'utf8' }).trim()
  const commit = (files) => {
    for (const [path, text] of Object.entries(files)) {
      if (text === null) {
        rmSync(join(dir, path))
        continue
      }
      mkdirSync(dirname(join(dir, path)), { recursive: true })
      writeFileSync(join(dir, path), text)
    }
    git('add', '-A')
    git('-c', 'user.name=t', '-c', 'user.email=t@example.com', '-c', 'commit.gpgsign=false', 'commit', '-q', '--allow-empty', '-m', 'c')
    return git('rev-parse', 'HEAD')
  }
  git('init', '-q', '-b', 'main')
  let baseSha = commit({ 'README.md': 'x\n', 'foam/board/card.md': 'card\n', ...base })
  git('checkout', '-q', '-b', 'pr')
  steps.forEach(commit)
  const head = git('rev-parse', 'HEAD')
  if (baseAfter) {
    git('checkout', '-q', 'main')
    baseSha = commit(baseAfter)
  }
  return { dir, base: baseSha, head }
}

const noEvents = () => {
  throw new Error('events read without a change under the folder')
}

async function run(base, steps, { events = noEvents, baseAfter } = {}) {
  const repo = fixture(base, steps, { baseAfter })
  try {
    const labelEvents = typeof events === 'function' ? events : () => events
    return await check({ cwd: repo.dir, base: repo.base, head: repo.head, owner: 'owner', labelEvents })
  }
  finally {
    rmSync(repo.dir, { recursive: true, force: true })
  }
}

const labeled = (login, event = 'labeled', name = LABEL) => ({ event, label: { name }, actor: { login } })

test('no mapping file on the base: pass, whatever the PR touches', async () => {
  const r = await run({}, [{ 'foam/board/card.md': 'moved\n' }])
  assert.equal(r.ok, true)
  assert.match(r.lines[0], /no \.fluffmind\.toml/)
})

test('a change under the folder fails and names the paths', async () => {
  const r = await run({ '.fluffmind.toml': MAPPING }, [{ 'foam/board/card.md': 'ready\n', 'foam/new.md': 'n\n', 'src/a.ts': 'a\n' }], { events: [] })
  assert.equal(r.ok, false)
  const text = r.lines.join('\n')
  assert.match(text, /^ {2}foam\/board\/card\.md$/m)
  assert.match(text, /^ {2}foam\/new\.md$/m)
  assert.doesNotMatch(text, /src\/a\.ts/)
  assert.match(text, /fluffmind note/)
})

test('a change elsewhere passes (and never reads the events)', async () => {
  const r = await run({ '.fluffmind.toml': MAPPING }, [{ 'src/a.ts': 'a\n', 'foamy/x.md': 'x\n' }])
  assert.equal(r.ok, true)
})

test('a commit then its revert under the folder: empty net diff, pass', async () => {
  const r = await run({ '.fluffmind.toml': MAPPING }, [{ 'foam/board/card.md': 'ready\n' }, { 'foam/board/card.md': 'card\n' }])
  assert.equal(r.ok, true)
})

test('a change the base made after the PR branched is not the PR\'s', async () => {
  const r = await run({ '.fluffmind.toml': MAPPING }, [{ 'src/a.ts': 'a\n' }], { baseAfter: { 'foam/board/card.md': 'from Fluffmind\n' } })
  assert.equal(r.ok, true)
})

test('a rename out of the folder counts its old path', async () => {
  const r = await run({ '.fluffmind.toml': MAPPING }, [{ 'foam/board/card.md': null, 'docs/card.md': 'card\n' }], { events: [] })
  assert.equal(r.ok, false)
  assert.match(r.lines.join('\n'), /^ {2}foam\/board\/card\.md$/m)
})

test('the folder matches in any case (one folder on a case-insensitive clone)', async () => {
  const r = await run({ '.fluffmind.toml': MAPPING }, [{ 'Foam/x.md': 'x\n' }], { events: [] })
  assert.equal(r.ok, false)
})

test('folder = "" (the vault root): any path but .fluffmind.toml fails', async () => {
  const root = 'vault = "docs"\nfolder = ""\n'
  assert.equal((await run({ '.fluffmind.toml': root }, [{ 'src/a.ts': 'a\n' }], { events: [] })).ok, false)
  assert.equal((await run({ '.fluffmind.toml': root }, [{ '.fluffmind.toml': 'vault = "other"\nfolder = ""\n' }])).ok, true)
})

test('a PR that moves `folder` in its own mapping is judged on the base\'s', async () => {
  const r = await run({ '.fluffmind.toml': MAPPING }, [{ '.fluffmind.toml': 'vault = "fluffmind"\nfolder = "elsewhere"\n', 'foam/board/card.md': 'ready\n' }], { events: [] })
  assert.equal(r.ok, false)
  assert.doesNotMatch(r.lines.join('\n'), /^ {2}\.fluffmind\.toml$/m)
})

test('a PR that deletes the mapping and edits the folder fails', async () => {
  const r = await run({ '.fluffmind.toml': MAPPING }, [{ '.fluffmind.toml': null, 'foam/board/card.md': 'ready\n' }], { events: [] })
  assert.equal(r.ok, false)
})

test('the mapping file and a file under the folder: fail; the mapping file alone: pass', async () => {
  const both = await run({ '.fluffmind.toml': MAPPING }, [{ '.fluffmind.toml': `${MAPPING}# note\n`, 'foam/x.md': 'x\n' }], { events: [] })
  assert.equal(both.ok, false)
  const alone = await run({ '.fluffmind.toml': MAPPING }, [{ '.fluffmind.toml': `${MAPPING}# note\n` }])
  assert.equal(alone.ok, true)
})

test('label docs-through-pr added by the owner: pass', async () => {
  const r = await run({ '.fluffmind.toml': MAPPING }, [{ 'foam/x.md': 'x\n' }], {
    events: [labeled('someone', 'labeled', 'bug'), labeled('Owner')],
  })
  assert.equal(r.ok, true)
  assert.match(r.lines.at(-1), /added by the repository owner/)
})

test('label added by another collaborator: fail, "label ignored: not added by the owner"', async () => {
  const r = await run({ '.fluffmind.toml': MAPPING }, [{ 'foam/x.md': 'x\n' }], {
    events: [labeled('owner'), labeled('owner', 'unlabeled'), labeled('collaborator')],
  })
  assert.equal(r.ok, false)
  assert.match(r.lines.at(-1), /label ignored: not added by the owner \(added by collaborator\)/)
})

test('label added by the owner then removed: fail', async () => {
  const r = await run({ '.fluffmind.toml': MAPPING }, [{ 'foam/x.md': 'x\n' }], {
    events: [labeled('owner'), labeled('collaborator', 'unlabeled')],
  })
  assert.equal(r.ok, false)
})

test('events that cannot be read: fail, the paths still listed', async () => {
  const r = await run({ '.fluffmind.toml': MAPPING }, [{ 'foam/x.md': 'x\n' }], {
    events: () => { throw new Error('issue events: HTTP 403') },
  })
  assert.equal(r.ok, false)
  assert.match(r.lines.join('\n'), /foam\/x\.md[\s\S]*not checked: issue events: HTTP 403/)
})

test('mappedFolder reads the CLI\'s mapping forms and refuses the rest', () => {
  assert.equal(mappedFolder('vault = "v"\nfolder = "foam/"  # docs\n'), 'foam')
  assert.equal(mappedFolder('folder = \'docs/foam\'\n'), 'docs/foam')
  assert.equal(mappedFolder('vault = "v"\n'), '')
  assert.equal(mappedFolder('vault = "v"\n[other]\nfolder = "x"\n'), '')
  assert.throws(() => mappedFolder('folder = 1\n'), /must be a string/)
  assert.throws(() => mappedFolder('folder = "a"\nfolder = "b"\n'), /twice/)
  // What the CLI's check_id refuses fails here too, never "matches nothing".
  for (const bad of ['/abs', '../x', 'a/.git', './foam', 'a//b', 'a\\\\b'])
    assert.throws(() => mappedFolder(`folder = "${bad}"\n`), /vault-relative/, bad)
})

test('a folder the CLI refuses on the base fails the check', async () => {
  await assert.rejects(run({ '.fluffmind.toml': 'folder = "../foam"\n' }, [{ 'src/a.ts': 'a\n' }]), /vault-relative/)
})

test('a base branch name reads its current tip (a stale event sha would miss a new mapping)', async () => {
  const repo = fixture({}, [{ 'foam/board/card.md': 'ready\n' }], { baseAfter: { '.fluffmind.toml': MAPPING } })
  try {
    const r = await check({ cwd: repo.dir, base: 'main', head: repo.head, owner: 'owner', labelEvents: () => [] })
    assert.equal(r.ok, false)
    assert.match(r.lines.join('\n'), /^ {2}foam\/board\/card\.md$/m)
  }
  finally {
    rmSync(repo.dir, { recursive: true, force: true })
  }
})

test('the command reads the PR\'s events from the API (paged) with the env it is given', async () => {
  const repo = fixture({ '.fluffmind.toml': MAPPING }, [{ 'foam/x.md': 'x\n' }])
  const seen = []
  const server = createServer((req, res) => {
    seen.push({ url: req.url, auth: req.headers.authorization })
    const page = new URL(req.url, 'http://x').searchParams.get('page')
    const body = page === '1' ? Array.from({ length: 100 }, () => labeled('bot', 'labeled', 'other')) : [labeled('owner')]
    res.setHeader('content-type', 'application/json')
    res.end(JSON.stringify(body))
  })
  await new Promise(ok => server.listen(0, '127.0.0.1', ok))
  try {
    const env = {
      ...process.env,
      GITHUB_API_URL: `http://127.0.0.1:${server.address().port}`,
      GITHUB_REPOSITORY: 'o/r',
      PR_NUMBER: '7',
      REPO_OWNER: 'owner',
      GITHUB_TOKEN: 'read-only',
    }
    const { stdout } = await promisify(execFile)('node', [SCRIPT, repo.base, repo.head], { cwd: repo.dir, env })
    assert.match(stdout, /let through/)
    assert.deepEqual(seen.map(s => s.url), ['/repos/o/r/issues/7/events?per_page=100&page=1', '/repos/o/r/issues/7/events?per_page=100&page=2'])
    assert.equal(seen[0].auth, 'Bearer read-only')
  }
  finally {
    server.close()
    rmSync(repo.dir, { recursive: true, force: true })
  }
})
