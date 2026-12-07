// Shared fixture for the parity suite. Tests use roles, labels and data-testids that the
// prototype and the app both expose; target-specific setup lives only in `open()`.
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
}

interface Entry { card: string, done: boolean }
export const items: Record<string, Entry> = status.items
export const screens: Record<string, Entry> = status.screens

/**
 * The app target is one running instance (PARITY_APP_MODE / PARITY_APP_LOCK). Returns null when
 * a test's shape matches it, else the reason it cannot run. A `done` item must run, so for one
 * (`required`) a mismatch throws instead: done items fail, they never skip.
 */
export function shapeGate (opts: OpenOptions, required: boolean, env: NodeJS.ProcessEnv = process.env): string | null {
  const mode = env.PARITY_APP_MODE ?? 'solo'
  const lock = env.PARITY_APP_LOCK ?? 'none'
  let reason: string | null = null
  if (opts.mode && opts.mode !== mode)
    reason = `needs a ${opts.mode} instance (PARITY_APP_MODE=${mode})`
  else if ((opts.lock ?? 'none') !== lock)
    reason = `needs lock "${opts.lock ?? 'none'}" (PARITY_APP_LOCK=${lock})`
  if (reason && required)
    throw new Error(`done in status.json but cannot run on this app instance: ${reason}. Run an instance of that shape.`)
  return reason
}

export class UI {
  /** `required`: the test's item or screen is done, so it must run on the app target. */
  constructor (readonly page: Page, readonly target: Target, readonly required = false) {}

  /** The same target and requirement on another page (a second tab of the same test). */
  on (page: Page) { return new UI(page, this.target, this.required) }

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
    const skip = shapeGate(opts, this.required)
    test.skip(!!skip, skip ?? '')
    await this.page.goto(path)
  }

  /** In-app navigation to a path, without a fresh page load on either target. */
  async go (path: string) {
    if (this.target === 'prototype')
      await this.page.evaluate(p => { location.hash = p }, path)
    else
      await this.page.goto(path)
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

export const today = () => new Date().toISOString().slice(0, 10)

export const test = base.extend<{ ui: UI }>({
  ui: async ({ page }, use, info) => {
    const target = info.project.name as Target
    // An item stays `fixme` on the app until its card sets `done: true` in status.json.
    const id = info.annotations.find(a => a.type === 'parity-item')?.description
    if (id && target === 'app' && !items[id].done)
      test.fixme(true, `${id}: to do on the app (card ${items[id].card})`)
    const screen = info.annotations.find(a => a.type === 'parity-screen')?.description
    const done = id ? items[id].done : screen ? screens[screen].done : false
    await use(new UI(page, target, target === 'app' && done))
  },
})

/**
 * Name and details of the test for one parity checklist item (foam/board/epic-ui-redesign.md):
 * `test(...item('shell.tabs', '…'), async ({ page, ui }) => { … })`.
 */
export function item (id: string, title: string): [string, TestDetails] {
  const entry = items[id]
  if (!entry)
    throw new Error(`${id}: missing from e2e/parity/status.json`)
  return [`${id} ${title}`, { tag: [`@${entry.card}`], annotation: { type: 'parity-item', description: id } }]
}
