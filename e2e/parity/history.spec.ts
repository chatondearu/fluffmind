// The History panel and the retention setting (card history-4, PRD-054 F10, F8). Not a parity item:
// the prototype has no version store. Its own instance: a version is stored when an author's
// writing session ends, and a server shutdown ends every session, so the test restarts it.
import path from 'node:path'
import type { APIRequestContext, Page } from '@playwright/test'
import { expect, freePort, TEAM_PASSWORD, test } from './parity'

async function signIn (request: APIRequestContext, url: string, email: string) {
  const res = await request.post(`${url}/login`, { data: { email, password: TEAM_PASSWORD } })
  expect(res.status(), `sign in ${email}`).toBe(200)
}

/** Opens the note's History panel from the palette, once the note is shown. */
async function openHistory (page: Page, url: string) {
  await page.goto(`${url}/v/handbook/n/guides/versioned`)
  await expect(page.getByRole('heading', { level: 1, name: 'Versioned' })).toBeVisible()
  await page.keyboard.press('ControlOrMeta+k')
  await page.getByRole('combobox').fill('Show history')
  await page.keyboard.press('Enter')
  const panel = page.getByRole('dialog', { name: /History of/ })
  await expect(panel.locator('.history-version').first()).toBeVisible()
  return panel
}

test('history: two sessions, preview, diff, restore, delete, clear, retention (card history-4)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(180_000)
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-history')
  const instance = await startInstance({ bin, out, port: await freePort(), only: 'handbook' })
  const write = async (content: string, expectedContentHash?: string) => {
    const res = await page.request.put(`${instance.url}/api/notes/guides/versioned?vault=handbook`, { data: { content, expectedContentHash } })
    expect(res.ok()).toBe(true)
    return (await res.json()).contentHash as string
  }
  try {
    // Session 1 writes the first text, the restart ends it; session 2 replaces it.
    let hash = await write('# Versioned\n\nFirst text.\n')
    await instance.restart()
    hash = await write('# Versioned\n\nSecond text.\n', hash)
    await instance.restart()
    await write('# Versioned\n\nThird text.\n', hash)

    await page.goto(`${instance.url}/v/handbook/n/guides/versioned`)
    // The shortcut is bound once the shell has mounted: wait for the note first.
    await expect(page.getByRole('heading', { level: 1, name: 'Versioned' })).toBeVisible()
    await page.keyboard.press('ControlOrMeta+k')
    await page.getByRole('combobox').fill('Show history')
    await page.keyboard.press('Enter')
    const panel = page.getByRole('dialog', { name: /History of/ })
    await expect(panel).toBeVisible()
    const versions = panel.locator('.history-version')
    await expect(versions.first()).toBeVisible()
    expect(await versions.count()).toBeGreaterThanOrEqual(2)

    // Preview, then the diff against the file as it is.
    await versions.last().click()
    await expect(panel.getByRole('region', { name: 'Text of this version' })).toContainText('First text.')
    await panel.getByRole('button', { name: 'Compare with current' }).click()
    await expect(panel.getByRole('list', { name: /Changes from this version/ })).toContainText('Third text.')
    await page.setViewportSize({ width: 375, height: 812 })
    const foot = (await panel.locator('.history-foot').boundingBox())!
    expect(foot.y + foot.height).toBeGreaterThan(812 - 120)
    await page.setViewportSize({ width: 1440, height: 900 })

    // Restore.
    await panel.getByRole('button', { name: 'Restore this version…' }).click()
    await page.getByRole('dialog').getByRole('button', { name: 'Restore', exact: true }).click()
    await expect(panel).toBeHidden()
    await expect.poll(async () => (await (await page.request.get(`${instance.url}/api/notes/guides/versioned?vault=handbook`)).json()).note.content).toContain('First text.')

    // An owner deletes a version, then clears the history.
    await page.keyboard.press('ControlOrMeta+k')
    await page.getByRole('combobox').fill('Show history')
    await page.keyboard.press('Enter')
    // The panel opens empty, then loads the list in one answer: count once it is there.
    await expect(versions.first()).toBeVisible()
    const before = await versions.count()
    await versions.first().click()
    await panel.getByRole('button', { name: 'Delete this version…' }).click()
    await page.getByRole('dialog').getByRole('button', { name: 'Delete version' }).click()
    await expect(versions).toHaveCount(before - 1)
    await panel.getByRole('button', { name: 'Clear history…' }).click()
    await page.getByRole('dialog').getByRole('button', { name: 'Clear history', exact: true }).click()
    await expect(panel.getByText('No versions yet')).toBeVisible()
    await panel.getByRole('button', { name: 'Close' }).first().click()

    // Retention.
    await page.goto(`${instance.url}/settings/vault?vault=handbook`)
    const keep = page.getByLabel('Keep versions and deleted items for')
    await keep.selectOption({ label: '90 days' })
    await expect(page.getByText('Vault settings saved.')).toBeVisible()
    await page.reload()
    await expect(page.getByLabel('Keep versions and deleted items for').locator('option:checked')).toHaveText('90 days')
    for (const [width, height] of [[375, 812], [768, 1024], [1440, 900]] as const) {
      await page.setViewportSize({ width, height })
      await test.info().attach(`history-${width}`, { body: await page.screenshot(), contentType: 'image/png' })
    }
  }
  finally {
    await instance.stop()
  }
})

// A team instance: the admin owns the vault, a reader and a writer join through invitations.
test('history: a read member only previews and compares, a write member also restores (card history-4b)', async ({ page, browser }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(180_000)
  const { startInstance } = await import('./instances.mjs')
  const out = path.join(__dirname, '../../target/parity-history-members')
  const instance = await startInstance({ bin, out, port: await freePort(), team: true, only: 'handbook' })
  try {
    const { url } = instance
    await signIn(page.request, url, 'ada@example.org')
    const write = async (content: string, expectedContentHash?: string) => {
      const res = await page.request.put(`${url}/api/notes/guides/versioned?vault=handbook`, { data: { content, expectedContentHash } })
      expect(res.ok()).toBe(true)
      return (await res.json()).contentHash as string
    }
    const hash = await write('# Versioned\n\nFirst text.\n')
    await instance.restart()
    await write('# Versioned\n\nSecond text.\n', hash)
    await instance.restart()

    for (const role of ['read', 'write'] as const) {
      const email = `${role}-member@example.org`
      const invite = await page.request.post(`${url}/api/admin/invitations`, { data: { vault: 'handbook', role } })
      const accepted = await fetch(`${url}${(await invite.json()).path}`, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ name: role, email, password: TEAM_PASSWORD }),
      })
      expect(accepted.ok, `invitation ${role}`).toBe(true)

      const context = await browser.newContext()
      try {
        const member = await context.newPage()
        await signIn(member.request, url, email)
        const panel = await openHistory(member, url)
        const versions = panel.locator('.history-version')
        await expect(versions).toHaveCount(2)
        const ownerOnly = panel.getByRole('button', { name: /^(Delete this version|Clear history)/ })
        const restore = panel.getByRole('button', { name: 'Restore this version…' })
        await expect(ownerOnly).toHaveCount(0)

        await versions.last().click()
        await expect(panel.getByRole('region', { name: 'Text of this version' })).toContainText('First text.')
        await panel.getByRole('button', { name: 'Compare with current' }).click()
        await expect(panel.getByRole('list', { name: /Changes from this version/ })).toContainText('Second text.')
        await expect(restore).toHaveCount(role === 'write' ? 1 : 0)
        await expect(ownerOnly).toHaveCount(0)

        // The binary refuses what the panel does not offer.
        const list = await (await member.request.get(`${url}/api/history?id=guides/versioned&vault=handbook`)).json()
        const version = `${url}/api/history/${list.versions[0].id}`
        expect((await member.request.delete(`${version}?vault=handbook`, { data: {} })).status()).toBe(403)
        expect((await member.request.delete(`${url}/api/history?id=guides/versioned&vault=handbook`, { data: {} })).status()).toBe(403)
        if (role === 'read')
          expect((await member.request.post(`${version}/restore?vault=handbook`, { data: { expectedContentHash: '' } })).status()).toBe(403)
      }
      finally {
        await context.close()
      }
    }
  }
  finally {
    await instance.stop()
  }
})
