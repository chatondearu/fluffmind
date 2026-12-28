// @vitest-environment happy-dom
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'

import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'

// The script the desktop window injects (crates/fluffmind-server, `desktop::LINKS_JS`).
const script = resolve(process.cwd(), '../../crates/fluffmind-server/src/links.js')
const open = vi.fn()

beforeAll(() => {
  window.open = open
  new Function(readFileSync(script, 'utf8'))()
})
beforeEach(() => {
  open.mockClear()
  document.body.innerHTML = ''
})

/** A plain left click on a link with `href`, after `handler` (the app's own) saw it. */
function click(href: string, handler?: { capture: boolean }) {
  const pane = document.body.appendChild(document.createElement('div'))
  const a = pane.appendChild(document.createElement('a'))
  a.setAttribute('href', href)
  // `VaultTreeItem` listens on the link, `NotePane` on its section, in the capture phase.
  if (handler) (handler.capture ? pane : a).addEventListener('click', e => e.preventDefault(), handler.capture)
  const event = new MouseEvent('click', { bubbles: true, cancelable: true, button: 0 })
  a.dispatchEvent(event)
  return event
}

describe('the desktop window\'s link clicks', () => {
  it('leaves a click the app took to the app', () => {
    for (const capture of [false, true]) click('/api/attachments/a.png?vault=notes', { capture })
    expect(open).not.toHaveBeenCalled()
  })

  it('sends an untaken click to a file or off the app to the browser, and no other', () => {
    for (const href of ['/api/attachments/a.pdf', '/s/token', 'https://example.com/']) {
      expect(click(href).defaultPrevented, href).toBe(true)
    }
    expect(open).toHaveBeenCalledTimes(3)
    open.mockClear()
    click('/v/notes/n/a')
    expect(open).not.toHaveBeenCalled()
  })
})
