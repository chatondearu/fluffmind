import type { ChildProcess } from 'node:child_process'
import { spawn } from 'node:child_process'
import { cpSync, existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'

import { openDailyNote, type DailyApi } from './daily-note'

// "Today's note" against the Rust binary on a Foam vault fixture (PRD-044 decision 7, UI-5
// acceptance): the template from `.foam/templates/daily-note.md`, its filepath, a second
// click opening the existing note, the journal fallback. CI builds the binary and sets
// FLUFFMIND_CORE_BIN (job `parity`); locally `cargo build -p fluffmind-server` is enough.
const bin = process.env.FLUFFMIND_CORE_BIN || resolve(import.meta.dirname, '../../../../target/debug/fluffmind')
if (process.env.FLUFFMIND_CORE_BIN && !existsSync(bin))
  throw new Error(`FLUFFMIND_CORE_BIN does not exist: ${bin}`)

const NOW = new Date(2026, 11, 8, 9, 5, 3)

describe.skipIf(!existsSync(bin))('today\'s note on a Foam vault, against the core', () => {
  let root = ''
  let vault = ''
  let url = ''
  let server: ChildProcess | undefined

  // The app's calls (useShell.todaysNote), over real HTTP.
  const api: DailyApi = {
    template: async () => (await (await fetch(`${url}/api/daily-template`)).json()).template,
    create: async (id, content) => {
      const response = await fetch(`${url}/api/notes`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ id, content }),
      })
      if (response.status === 409) return false
      expect(response.status, await response.clone().text()).toBe(200)
      return true
    },
  }

  beforeAll(async () => {
    root = mkdtempSync(join(tmpdir(), 'fluffmind-daily-'))
    vault = join(root, 'vault')
    cpSync(join(import.meta.dirname, 'fixtures/foam-vault'), vault, { recursive: true })
    const port = 20000 + Math.floor(Math.random() * 20000)
    url = `http://127.0.0.1:${port}`
    server = spawn(bin, ['serve', '--vault', vault, '--data-dir', join(root, 'data'), '--port', String(port)], {
      env: { PATH: process.env.PATH, HOME: root },
      stdio: 'ignore',
    })
    for (let i = 0; ; i++) {
      if (await fetch(`${url}/health`).then(r => r.ok, () => false)) break
      if (i === 100) throw new Error(`the core did not start at ${url}`)
      await new Promise(r => setTimeout(r, 100))
    }
  })

  afterAll(() => {
    server?.kill()
    rmSync(root, { recursive: true, force: true })
  })

  it('creates the note from the template at its filepath, then opens it again', async () => {
    expect(await openDailyNote(api, NOW)).toEqual({ id: 'journal/2026/12-08', created: true })
    const file = join(vault, 'journal/2026/12-08.md')
    const written = readFileSync(file, 'utf8')
    expect(written).toBe('---\ntags: [daily]\ntype: Tuesday\n---\n# Tuesday, December 08\n\nWeek 50 of 2026. Unknown: $NOT_A_FOAM_VARIABLE.\n\n## Tasks\n- [ ] \n')
    const read = await (await fetch(`${url}/api/notes/journal/2026/12-08`)).json()
    expect(read.note.frontmatter).toEqual({ tags: ['daily'], type: 'Tuesday' })

    // A second click: the same note, left as it is.
    expect(await openDailyNote(api, NOW)).toEqual({ id: 'journal/2026/12-08', created: false })
    expect(readFileSync(file, 'utf8')).toBe(written)
  })

  it('falls back to journal/YYYY-MM-DD.md without the template', async () => {
    rmSync(join(vault, '.foam'), { recursive: true })
    expect(await openDailyNote(api, NOW)).toEqual({ id: 'journal/2026-12-08', created: true })
    const read = await (await fetch(`${url}/api/notes/journal/2026-12-08`)).json()
    expect(read.note.frontmatter).toEqual({ tags: ['journal'] })
    expect(read.note.title).toBe('2026-12-08')
  })
})
