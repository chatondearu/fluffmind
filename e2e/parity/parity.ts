// Shared fixture for the parity suite. Tests use roles, labels and data-testids that the
// prototype and the app both expose; target-specific setup lives only in `open()`.
import { type AddressInfo, createServer } from 'node:net'
import path from 'node:path'
import { test as base, expect, type Locator, type Page, type TestDetails } from '@playwright/test'
import status from './status.json'

export { expect }

export type Target = 'prototype' | 'app'
export type Mode = 'solo' | 'team'
export type Lock = 'none' | 'pin' | 'password' | 'users'

export interface OpenOptions {
  mode?: Mode
  lock?: Lock
  /** OS colour scheme; the stored theme is "System" on both targets. */
  scheme?: 'light' | 'dark'
  /**
   * App only, team shape: who `open()` signs in as (README.md § Targets). `ada` (default) is the
   * admin, who owns every vault; `linus` is a `core` member (Handbook owner, Archive read, no
   * neomind), for the read-only checks. The prototype has one viewer and ignores it.
   */
  user?: keyof typeof TEAM_ACCOUNTS
}

interface Entry { card: string, done: boolean }
export const items: Record<string, Entry> = status.items
export const screens: Record<string, Entry> = status.screens

/** A running app instance: one `app*` project of playwright.config.ts. */
export interface Instance { name: string, mode: Mode, lock: Lock }

/** Team instance accounts `open()` signs in with (data.js users, seeded by e2e/parity/instances.mjs). */
const TEAM_ACCOUNTS = { ada: 'ada@example.org', linus: 'linus@example.org' }
export const TEAM_PASSWORD = 'fluffmind-parity'

/**
 * On the app, a team test with no lock is a signed-in member: its instance has lock `users`,
 * and `open()` signs in first (the prototype has no sign-in for it).
 */
function signsIn (opts: OpenOptions) { return opts.mode === 'team' && (opts.lock ?? 'none') === 'none' }

/**
 * Each app project is one running instance of one shape. Returns null when a test's shape is
 * this instance's, else the reason it does not run here: another instance of the run runs it,
 * or none does. A `done` item must run, so for one (`required`) that last case throws instead:
 * done items fail, they never skip.
 */
export function shapeGate (opts: OpenOptions, required: boolean, here: Instance, run: Instance[] = [here]): string | null {
  const lock = signsIn(opts) ? 'users' : opts.lock ?? 'none'
  const fits = (i: Instance) => (!opts.mode || opts.mode === i.mode) && lock === i.lock
  if (fits(here))
    return null
  const other = run.find(fits)
  if (other)
    return `runs on the ${other.name} instance`
  const reason = opts.mode && opts.mode !== here.mode
    ? `needs a ${opts.mode} instance (${here.name}: ${here.mode})`
    : `needs lock "${lock}" (${here.name}: ${here.lock})`
  if (required)
    throw new Error(`done in status.json but no app instance of this run can run it: ${reason}. Run an instance of that shape.`)
  return reason
}

/** State of one test, shared by its pages (`UI.on`). */
interface TestState {
  opened: boolean
  /** The test's own app instance, once started (a `@mutates` test with PARITY_APP_BIN), else ''. */
  base: string
  /** Starts that instance in the shape of the test's first `open()`. */
  own?: (lock: Lock) => Promise<string>
}

export class UI {
  /** `required`: the test's item or screen is done, so it must run on the app target. */
  constructor (readonly page: Page, readonly target: Target, readonly required = false, private readonly shared: TestState = { opened: false, base: '' }) {}

  get base () { return this.shared.base }

  /** The same target and requirement on another page (a second tab of the same test). */
  on (page: Page) { return new UI(page, this.target, this.required, this.shared) }

  /** Opens an app path such as `/v/handbook/n/index` (the prototype serves it as a hash route). */
  async open (path: string, opts: OpenOptions = {}) {
    await this.page.emulateMedia({ colorScheme: opts.scheme ?? 'light' })
    if (this.target === 'prototype') {
      await this.page.addInitScript((o) => {
        // First load only: later reloads keep what the test changed.
        if (sessionStorage.getItem('parity-init'))
          return
        sessionStorage.setItem('parity-init', '1')
        localStorage.setItem('fm-proto-mode', o.mode)
        localStorage.setItem('fm-proto-lock', o.lock)
        localStorage.setItem('fm-proto-theme', 'system')
        localStorage.setItem('fm-proto-proto-open', '0')
      }, { mode: opts.mode ?? 'team', lock: opts.lock ?? 'none' })
      await this.page.goto(`#${path}`)
      return
    }
    const { project, config, tags } = test.info()
    // Only the solo instance has a project for its vault-changing tests (app-mutates).
    if (tags.includes(MUTATES) && opts.mode === 'team')
      throw new Error(`a ${MUTATES} test runs on the solo app instance only: give the team one an app-team-mutates project first`)
    if (this.shared.own && !this.shared.opened) {
      // Its own fresh instance, locked as the test asks (`lock.lockout` locks it out for good).
      this.shared.base = await this.shared.own(opts.lock ?? 'none')
    }
    else if (!this.shared.base) {
      const instance = (p: typeof project): Instance => ({ name: p.name, ...p.metadata as { mode: Mode, lock: Lock } })
      const here = instance(project)
      // Only a test's first open() may hand it to another instance: a later shape that this
      // instance lacks (a test mixing solo and team pages) has no instance that runs it whole.
      const run = this.shared.opened ? [here] : config.projects.filter(p => p.metadata.mode).map(instance)
      const skip = shapeGate(opts, this.required, here, run)
      test.skip(!!skip, skip ?? '')
    }
    this.shared.opened = true
    await this.page.addInitScript(() => {
      // First load only, as for the prototype: later reloads keep what the test changed.
      if (sessionStorage.getItem('parity-init'))
        return
      sessionStorage.setItem('parity-init', '1')
      // The prototype starts with these folders open (app.js `S.expanded`); the app keeps a
      // vault's open folders in localStorage (UI-3), so start it the same way.
      localStorage.setItem('fluffmind-sidebar-expanded:handbook', '["guides"]')
      localStorage.setItem('fluffmind-sidebar-expanded:neomind', '["memory"]')
    })
    if (signsIn(opts)) {
      // The request context shares the page's cookies, so the session cookie applies to goto().
      const email = TEAM_ACCOUNTS[opts.user ?? 'ada']
      const res = await this.page.request.post('/login', { data: { email, password: TEAM_PASSWORD } })
      expect(res.ok(), `sign in as ${email}: ${res.status()}`).toBe(true)
    }
    await this.page.goto(this.base + path)
  }

  /** In-app navigation to a path, without a fresh page load on either target. */
  async go (path: string) {
    if (this.target === 'prototype')
      await this.page.evaluate(p => { location.hash = p }, path)
    else
      await this.page.goto(this.base + path)
  }

  sidebar () { return this.page.getByRole('navigation', { name: 'Vault' }) }
  title () { return this.page.getByRole('main').getByRole('heading', { level: 1 }).first() }
  block (type: string, text?: string | RegExp) {
    const b = this.page.getByTestId(`block-${type}`)
    return text ? b.filter({ hasText: text }) : b
  }

  blockText (type: string, text: string | RegExp) { return this.block(type, text).getByTestId('block-text') }
  async cssVar (name: string) {
    return this.page.evaluate(n => getComputedStyle(document.documentElement).getPropertyValue(n).trim(), name)
  }
}

/** Product of the opacities of an element and its ancestors (hover/focus-revealed controls). */
export function effectiveOpacity (loc: Locator) {
  return loc.evaluate((el) => {
    let o = 1
    for (let e: Element | null = el; e; e = e.parentElement) o *= +getComputedStyle(e).opacity
    return o
  })
}

/** Mobile rule (owner, 2026-12-07, "mobile tout en bas"): a primary control sits in the lowest quarter of the viewport. */
export async function expectNearBottom (loc: Locator) {
  const box = (await loc.boundingBox())!
  const height = loc.page().viewportSize()!.height
  expect(box.y).toBeGreaterThanOrEqual(height * 0.75)
  expect(box.y + box.height).toBeLessThanOrEqual(height + 1)
}

/** Fires a paste event carrying the given clipboard data on an element. */
export function paste (loc: Locator, text: string, html?: string) {
  return loc.evaluate((el, d) => {
    const dt = new DataTransfer()
    dt.setData('text/plain', d.text)
    if (d.html)
      dt.setData('text/html', d.html)
    el.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }))
  }, { text, html })
}

/**
 * The Markdown source's text, a textarea's (the prototype, the app before its editor loads) or
 * the app's source view (ADR-030: CodeMirror's text box, one block per line).
 */
export async function expectSource (loc: Locator, text: RegExp) {
  await expect.poll(() => loc.evaluate(el => el instanceof HTMLTextAreaElement ? el.value : (el as HTMLElement).innerText)).toMatch(text)
}

export const today = () => new Date().toISOString().slice(0, 10)

/**
 * Wait for the app behind a PIN typed on the lock page: the debug binary's argon2id check
 * takes seconds when several tests unlock the PIN instance at once.
 */
export const UNLOCK_TIMEOUT = 15_000

export const test = base.extend<{ ui: UI }>({
  ui: async ({ page }, use, info) => {
    const target: Target = info.project.name === 'prototype' ? 'prototype' : 'app'
    // An item stays `fixme` on the app until its card sets `done: true` in status.json.
    const id = info.annotations.find(a => a.type === 'parity-item')?.description
    if (id && target === 'app' && !items[id].done)
      test.fixme(true, `${id}: to do on the app (card ${items[id].card})`)
    const screen = info.annotations.find(a => a.type === 'parity-screen')?.description
    const done = id ? items[id].done : screen ? screens[screen].done : false
    // A test that changes the vault gets a fresh instance of its own (README.md § Targets):
    // edits persist, so two such tests on one instance would see each other's changes. Its
    // first open() starts it, in that open()'s lock.
    const bin = process.env.PARITY_APP_BIN
    let stop: (() => Promise<void>) | undefined
    const own = target === 'app' && bin && info.tags.includes(MUTATES)
      ? async (lock: Lock) => {
        const { startInstance } = await import('./instances.mjs')
        const started = await startInstance({ bin, out: path.join(__dirname, '../../target', `parity-test-${info.testId}`), port: await freePort(), lock })
        stop = started.stop
        return started.url
      }
      : undefined
    try {
      await use(new UI(page, target, target === 'app' && done, { opened: false, base: '', own }))
    }
    finally {
      await stop?.()
    }
  },
})

/** A TCP port nothing listens on right now. */
export function freePort (): Promise<number> {
  return new Promise((resolve, reject) => {
    const server = createServer()
    server.once('error', reject)
    server.listen(0, '127.0.0.1', () => {
      const { port } = server.address() as AddressInfo
      server.close(() => resolve(port))
    })
  })
}

/**
 * Name and details of the test for one parity checklist item (foam/board/epic-ui-redesign.md):
 * `test(...item('shell.tabs', '…'), async ({ page, ui }) => { … })`.
 *
 * `mutates`: the test changes the app's vault for good (creates, deletes or edits a note). On
 * the app it runs in the `app-mutates` project, on a fresh solo instance of its own when the
 * suite starts them (PARITY_APP_BIN), else on that project's shared one (README.md § Targets).
 *
 * `part`: one shape of an item no single app instance runs whole (a solo page and a team
 * page): the item has one test per part, each opening its own shape (README.md § Targets).
 */
export function item (id: string, title: string, opts: { mutates?: boolean, part?: string } = {}): [string, TestDetails] {
  const entry = items[id]
  if (!entry)
    throw new Error(`${id}: missing from e2e/parity/status.json`)
  const tag = [`@${entry.card}`, ...(opts.mutates ? [MUTATES] : [])]
  const name = opts.part ? `${id} (${opts.part}) ${title}` : `${id} ${title}`
  return [name, { tag, annotation: { type: 'parity-item', description: id } }]
}

export const MUTATES = '@mutates'
