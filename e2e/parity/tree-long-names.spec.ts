// Card tree-long-names (#244, DESIGN.md `sidebar-row`): a long note or folder name never widens
// the sidebar or pushes the row's `⋯` out of reach. It fades out (a mask, no ellipsis) only
// when it overflows, the full name shows in a tooltip and stays the link's accessible name.
// At 1440 and 768 px (sidebar) and 375 px (drawer). Not a parity item: the prototype has no
// row menu (like tree-move.spec.ts). On a solo instance of its own, Handbook alone.
import path from 'node:path'
import type { Locator, Page } from '@playwright/test'
import { expect, freePort, test } from './parity'

const TITLE = 'A note whose title goes on and on '.repeat(4).slice(0, 120)
const FOLDER = 'archive-of-the-long-project-'.repeat(3).slice(0, 80)

const NOTES: Record<string, string> = {
  long: `# ${TITLE}\n`,
  [`${FOLDER}/inside`]: '# Inside\n',
  short: '# Short\n',
}

const tree = (page: Page) => page.getByRole('navigation', { name: 'Vault' })

/** A row whose name overflows: faded (not ellipsed), its `⋯` inside the sidebar and working. */
async function checkLongRow (page: Page, row: Locator, name: string) {
  const nav = (await tree(page).boundingBox())!
  const label = row.locator('.row-name')
  await expect(label).toHaveClass(/\bcut\b/)
  await expect(label).toHaveCSS('text-overflow', 'clip')
  await expect(label).toHaveCSS('mask-image', /linear-gradient/)
  await row.hover()
  const more = row.getByRole('button', { name: `More actions for ${name}` })
  const box = (await more.boundingBox())!
  expect(box.x).toBeGreaterThanOrEqual(nav.x)
  expect(box.x + box.width).toBeLessThanOrEqual(nav.x + nav.width)
  await more.click()
  await expect(page.getByRole('menu').getByRole('menuitem', { name: 'Rename…' })).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('menu')).toHaveCount(0)
}

async function checkSidebar (page: Page, width: number) {
  const scroll = tree(page).locator('.sidebar-scroll')
  expect(await scroll.evaluate(el => el.scrollWidth - el.clientWidth)).toBe(0)
  expect(Math.round((await tree(page).boundingBox())!.width)).toBe(width)
  await checkLongRow(page, tree(page).locator('[data-path="long"]'), TITLE)
  await checkLongRow(page, tree(page).locator(`[data-path="${FOLDER}"]`), FOLDER)
  // A name that fits gets no fade and no tooltip.
  await expect(tree(page).locator('[data-path="short"] .row-name')).not.toHaveClass(/\bcut\b/)
}

test('long tree names fade out; the sidebar keeps its width and the row ⋯ its place (#244)', async ({ page }) => {
  const bin = process.env.PARITY_APP_BIN
  test.skip(test.info().project.name !== 'app' || !bin, 'starts its own instance: app target with PARITY_APP_BIN')
  test.setTimeout(120_000)
  expect(TITLE).toHaveLength(120)
  expect(FOLDER).toHaveLength(80)
  const out = path.join(__dirname, '../../target/parity-tree-long-names')
  const { startInstance } = await import('./instances.mjs')
  const instance = await startInstance({ bin: bin!, out, port: await freePort(), only: 'handbook' })
  try {
    const { url } = instance
    for (const [id, content] of Object.entries(NOTES)) {
      const res = await page.request.put(`${url}/api/notes/${id}?vault=handbook`, { data: { content } })
      expect(res.ok(), id).toBe(true)
    }
    // The long note is the current page (`aria-current`) and pinned.
    expect((await page.request.put(`${url}/api/vaults/handbook/prefs/pins`, { data: { pins: ['long'] } })).ok()).toBe(true)
    await page.goto(`${url}/v/handbook/n/long`)
    const link = tree(page).locator('[data-path="long"]').getByRole('link', { name: TITLE, exact: true })
    await expect(link).toHaveAttribute('aria-current', 'page')
    const sidebarWidth = Math.round((await tree(page).boundingBox())!.width)

    // 1440 px.
    await checkSidebar(page, sidebarWidth)
    // Hovering the name shows it whole. (The `⋯` button keeps its own tooltip open while it
    // has the focus, hence the filter.) Reka's `role="tooltip"` node is an `aria-hidden` copy
    // inside the visible bubble: `includeHidden` finds it, its parent is what the user sees.
    await link.locator('.row-name').hover()
    const tip = page.getByRole('tooltip', { includeHidden: true }).filter({ hasText: TITLE })
    await expect(tip).toHaveCount(1)
    await expect(tip.locator('..')).toBeVisible()
    // The "Pinned" row fades too.
    await expect(tree(page).getByTestId('sb-pinned').locator('.row-name')).toHaveClass(/\bcut\b/)

    // 768 px: still the sidebar, same width.
    await page.setViewportSize({ width: 768, height: 900 })
    await checkSidebar(page, sidebarWidth)

    // 375 px: the drawer.
    await page.setViewportSize({ width: 375, height: 812 })
    await page.getByRole('button', { name: 'Open sidebar' }).click()
    await expect(link).toBeVisible()
    await checkSidebar(page, Math.round((await tree(page).boundingBox())!.width))
  }
  finally {
    await instance.stop()
  }
})
