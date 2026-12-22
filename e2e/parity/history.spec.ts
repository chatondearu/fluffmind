// The History panel and the retention setting (card history-4, PRD-054 F10, F8). Not a parity item:
// the prototype has no version store. Its own instance: a version is stored when an author's
// writing session ends, and a server shutdown ends every session, so the test restarts it.
import path from 'node:path'
import { expect, freePort, test } from './parity'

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
