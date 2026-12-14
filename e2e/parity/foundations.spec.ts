// Epic § Foundations (UI-1 tokens, UI-2 components).
import { expect, item, test } from './parity'

const PRIMARY = 'rgb(86, 69, 212)'
const ERROR = 'rgb(212, 42, 42)'

test(...item('found.theme-tokens', 'light and dark tokens, no flash of the wrong theme'), async ({ page, ui }) => {
  // Records the canvas token on the first frame, before any app script could fix it up.
  await page.addInitScript(() => {
    requestAnimationFrame(() => {
      (window as any).__firstFrame = getComputedStyle(document.documentElement).getPropertyValue('--fm-canvas').trim()
    })
  })
  await ui.open('/v/handbook/n/index', { scheme: 'dark' })
  await expect(ui.title()).toBeVisible()
  // Poll: under load the first frame can land after the title is visible.
  await expect.poll(() => page.evaluate(() => (window as any).__firstFrame)).toBe('#191919')
  await expect(page.locator('body')).toHaveCSS('background-color', 'rgb(25, 25, 25)')
  await ui.sidebar().getByRole('button', { name: 'Light theme' }).click()
  expect(await ui.cssVar('--fm-canvas')).toBe('#ffffff')
  await expect(page.locator('body')).toHaveCSS('background-color', 'rgb(255, 255, 255)')
})

test(...item('found.system-theme', '"System" follows the OS colour scheme'), async ({ page, ui }) => {
  await ui.open('/v/handbook/n/index', { scheme: 'dark' })
  await expect(ui.title()).toBeVisible()
  expect(await ui.cssVar('--fm-canvas')).toBe('#191919')
  await page.emulateMedia({ colorScheme: 'light' })
  await expect.poll(() => ui.cssVar('--fm-canvas')).toBe('#ffffff')
})

test(...item('found.icons', 'line icons, no Unicode glyphs as icons'), async ({ page, ui }) => {
  await ui.open('/v/handbook/n/guides/onboarding')
  await expect(ui.title()).toBeVisible()
  const glyphs = await page.locator('button, a').evaluateAll(els =>
    els.filter(e => /^[☰×✕⋯…✓▸▾▶▼★☆⤢−+⚙🔒🔍]$/u.test((e.textContent || '').trim())).map(e => e.outerHTML.slice(0, 120)))
  expect(glyphs).toEqual([])
  if (ui.target === 'app') {
    // Prototype gap: it inlines Lucide-like SVGs; the app uses UnoCSS preset-icons (PRD-044 decision 6).
    await expect(page.locator('[class*="i-lucide-"]').first()).toBeAttached()
  }
  else {
    expect(await ui.sidebar().locator('svg').count()).toBeGreaterThan(10)
  }
})

test(...item('found.font', 'Inter and the brief type scale'), async ({ page, ui }) => {
  await ui.open('/v/handbook/n/guides/onboarding')
  await expect(ui.title()).toHaveCSS('font-size', '40px')
  await expect(ui.title()).toHaveCSS('font-weight', '600')
  await expect(page.locator('body')).toHaveCSS('font-size', '14px')
  expect(await page.locator('body').evaluate(b => getComputedStyle(b).fontFamily)).toMatch(/^"?Inter/)
  if (ui.target === 'app') {
    // Prototype gap: it falls back to the system font; the app self-hosts Inter.
    expect(await page.evaluate(() => [...document.fonts].some(f => /Inter/.test(f.family) && f.status === 'loaded'))).toBe(true)
  }
})

test(...item('found.i18n', 'UI strings from the EN / FR message files'), async ({ page, ui }) => {
  await ui.open('/settings/appearance')
  await expect(page.locator('html')).toHaveAttribute('lang', 'en')
  await expect(page.getByRole('heading', { level: 1, name: 'Appearance' })).toBeVisible()
  if (ui.target === 'app') {
    // Prototype gap: English only, no Language setting.
    await page.getByRole('radiogroup', { name: 'Language' }).getByRole('radio', { name: 'Français' }).check()
    await expect(page.locator('html')).toHaveAttribute('lang', 'fr')
    await expect(page.getByRole('heading', { level: 1, name: 'Apparence' })).toBeVisible()
  }
})

test(...item('found.buttons', 'button variants and labelled icon buttons'), async ({ page, ui }) => {
  await ui.open('/v/handbook/n/guides/onboarding')
  await expect(ui.title()).toBeVisible()
  const unnamed = await page.locator('button:visible').evaluateAll(bs => bs
    .filter(b => !(b.textContent || '').trim() && !b.getAttribute('aria-label') && !b.getAttribute('aria-labelledby') && !b.getAttribute('title'))
    .map(b => b.outerHTML.slice(0, 120)))
  expect(unnamed).toEqual([])
  await expect(page.getByRole('button', { name: 'Add property' })).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)')

  await ui.go('/settings/agents')
  await expect(page.getByRole('button', { name: 'Create token' })).toHaveCSS('background-color', PRIMARY)
  const revoke = page.getByRole('button', { name: 'Revoke' }).first()
  await expect(revoke).toHaveCSS('color', ERROR)
  await revoke.click()
  await expect(page.getByRole('dialog').getByRole('button', { name: 'Revoke' })).toHaveCSS('background-color', ERROR)
  await page.keyboard.press('Escape')

  // The app's Git block sits in Settings → Vault's Synchronisation tab (PRD-050 B9a); the prototype has none.
  await ui.go(ui.target === 'app' ? '/settings/vault?tab=sync' : '/settings/vault')
  await expect(page.getByRole('button', { name: 'Snapshot now' })).toHaveCSS('border-top-color', 'rgb(143, 139, 132)')
})

test(...item('found.fields', 'fields with label, help and error; radio groups; labelled checkboxes'), async ({ page, ui }) => {
  await ui.open('/onboarding')
  const name = page.getByLabel('Name', { exact: true })
  await page.getByRole('button', { name: 'Open vault' }).click()
  await expect(name).toHaveAttribute('aria-invalid', 'true')
  await expect(name).toHaveAccessibleDescription('Give the vault a name.')
  await expect(name).toBeFocused()
  await expect(page.getByLabel('Folder path')).toHaveAccessibleDescription(/folder/i)
  await expect(page.getByRole('radiogroup', { name: 'Snapshots' }).getByRole('radio')).toHaveCount(3)

  await ui.go('/v/handbook/graph')
  await expect(page.getByRole('checkbox', { name: 'Show orphans' })).toBeChecked()
  await expect(page.getByRole('combobox', { name: 'Colour by' })).toBeVisible()
})

test(...item('found.segmented-tabs', 'segmented control (aria-pressed) and ARIA underline tabs'), async ({ page, ui }) => {
  await ui.open('/v/handbook/n/guides/onboarding')
  const mode = page.getByRole('group', { name: 'Editor mode' })
  await expect(mode.getByRole('button', { name: 'Rendered' })).toHaveAttribute('aria-pressed', 'true')
  await expect(mode.getByRole('button', { name: 'Markdown' })).toHaveAttribute('aria-pressed', 'false')

  const tabs = page.getByRole('tablist', { name: 'Linked notes' })
  const outgoing = tabs.getByRole('tab', { name: /Outgoing/ })
  await outgoing.click()
  await expect(outgoing).toHaveAttribute('aria-selected', 'true')
  await expect(tabs.getByRole('tab', { name: /Backlinks/ })).toHaveAttribute('aria-selected', 'false')
  await expect(page.getByRole('tabpanel', { name: /Outgoing/ })).toBeVisible()
})

test(...item('found.menus', 'menus: arrows, Esc back to trigger, outside click, open above when no room'), async ({ page, ui }) => {
  await ui.open('/v/handbook/n/guides/onboarding')
  const trigger = page.getByRole('button', { name: /Vault: Handbook/ })
  await trigger.click()
  const menu = page.getByRole('menu', { name: 'Switch vault' })
  const items = menu.getByRole('menuitem')
  await expect(items.first()).toBeFocused()
  await page.keyboard.press('ArrowDown')
  await expect(items.nth(1)).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(menu).toBeHidden()
  await expect(trigger).toBeFocused()

  await trigger.click()
  await expect(menu).toBeVisible()
  await page.getByRole('main').click({ position: { x: 400, y: 300 } })
  await expect(menu).toBeHidden()

  // Short window, row scrolled to the bottom of the sidebar: no room for the menu below it.
  await page.setViewportSize({ width: 1440, height: 360 })
  const row = page.getByTestId('sb-notes').getByRole('link', { name: 'sprint-board' })
  await row.evaluate(e => e.scrollIntoView({ block: 'end' }))
  const more = page.getByRole('button', { name: 'More actions for sprint-board' })
  await more.click()
  const rowMenu = page.getByRole('menu', { name: /sprint-board/ })
  const m = (await rowMenu.boundingBox())!
  const a = (await more.boundingBox())!
  expect(m.y + m.height).toBeLessThanOrEqual(360)
  expect(m.y).toBeLessThan(a.y)
})

test(...item('found.dialog', 'modal dialog: focus inside, Esc, focus back, Enter submits'), async ({ page, ui }) => {
  await ui.open('/v/handbook/n/guides/onboarding')
  const more = page.getByRole('button', { name: 'More actions for Roadmap' })
  await more.click()
  await page.getByRole('menuitem', { name: 'Rename…' }).click()
  const dialog = page.getByRole('dialog', { name: 'Rename note' })
  await expect(dialog).toBeVisible()
  expect(await dialog.evaluate(d => d.contains(document.activeElement))).toBe(true)
  await page.keyboard.press('Escape')
  await expect(dialog).toBeHidden()
  await expect(more).toBeFocused()

  await more.click()
  await page.getByRole('menuitem', { name: 'Rename…' }).click()
  // The prototype renames by file path; the app by name only, in the same folder (PRD-047 Q3).
  const path = dialog.getByLabel(/^(File path|Name)$/)
  await path.fill('index')
  await path.press('Enter')
  await expect(path).toHaveAttribute('aria-invalid', 'true')
  await expect(path).toHaveAccessibleDescription(/already (exists|in)/)
})

test(...item('found.toasts', 'toasts: bottom centre, role=status, auto-dismiss, "Copied: …"'), async ({ page, ui }) => {
  await page.clock.install()
  await ui.open('/v/handbook/n/guides/onboarding')
  await page.getByRole('button', { name: 'Note actions' }).click()
  await page.getByRole('menuitem', { name: 'Copy link' }).click()
  const toast = page.getByRole('status').filter({ hasText: 'Copied: ' })
  await expect(toast).toContainText('guides/onboarding')
  const box = (await toast.boundingBox())!
  const vp = page.viewportSize()!
  expect(Math.abs(box.x + box.width / 2 - vp.width / 2)).toBeLessThan(4)
  expect(vp.height - (box.y + box.height)).toBeLessThan(48)
  await page.clock.fastForward(6000)
  await expect(toast).toBeHidden()
})

test(...item('found.secret', 'secret / endpoint box with a copy button'), async ({ page, ui }) => {
  await ui.open('/settings/agents')
  const box = page.getByTestId('secret').first()
  await expect(box).toContainText('/mcp')
  await box.getByRole('button', { name: 'Copy MCP endpoint' }).click()
  await expect(page.getByRole('status').filter({ hasText: 'Copied: ' })).toContainText('/mcp')
})
