// A page whose URL names no vault calls only the session's vaults (Coolify 404s, 2026-12-08:
// the SPA fell back to a vault `default`, which a fresh image, with vault `notes`, lacks).
// The app instances have no vault `default` either (test-vault.mjs). Not a parity item.
import { expect, test } from './parity'

for (const path of ['/', '/settings/appearance', '/graph']) {
  test(`first load of ${path}: every API call of the signed-in admin answers`, async ({ page, ui }) => {
    test.skip(ui.target === 'prototype', 'the prototype has no API')
    const failed: string[] = []
    // The sidebar's event stream opens last (the stream keeps the network busy: no networkidle).
    let streamed!: () => void
    const events = new Promise<void>((resolve) => { streamed = resolve })
    page.on('response', (r) => {
      const url = new URL(r.url())
      if (url.pathname.startsWith('/api/') && r.status() >= 400)
        failed.push(`${r.status()} ${url.pathname}${url.search}`)
      if (url.pathname === '/api/events')
        streamed()
    })
    await ui.open(path, { mode: 'team' })
    await expect(ui.sidebar()).toBeVisible()
    await events
    expect(failed).toEqual([])
  })
}
