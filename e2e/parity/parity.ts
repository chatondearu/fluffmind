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

export class UI {
  constructor (readonly page: Page, readonly target: Target) {}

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
    // The app target is one running instance: a test that needs another instance shape skips.
    const mode = process.env.PARITY_APP_MODE ?? 'solo'
    const lock = process.env.PARITY_APP_LOCK ?? 'none'
    test.skip(!!opts.mode && opts.mode !== mode, `needs a ${opts.mode} instance (PARITY_APP_MODE=${mode})`)
    test.skip((opts.lock ?? 'none') !== lock, `needs lock "${opts.lock ?? 'none'}" (PARITY_APP_LOCK=${lock})`)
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
    await use(new UI(page, target))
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
