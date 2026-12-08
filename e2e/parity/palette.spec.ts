// Epic § Command palette, quick switcher, tag view (UI-4).
import { expect, expectNearBottom, item, test, UNLOCK_TIMEOUT } from './parity'

const NOTE = '/v/handbook/n/guides/onboarding'

test(...item('palette.open', '⌘K palette: recent + commands, then notes (with snippets), tags, commands'), async ({ page, ui }) => {
  await ui.open(NOTE)
  await expect(ui.title()).toBeVisible()
  await page.keyboard.press('ControlOrMeta+k')
  const dialog = page.getByRole('dialog', { name: 'Command palette' })
  await expect(dialog.getByText('Recent', { exact: true })).toBeVisible()
  await expect(dialog.getByText('Commands', { exact: true })).toBeVisible()
  const input = dialog.getByRole('combobox')
  await input.fill('onboard')
  await expect(dialog.getByText('Notes', { exact: true })).toBeVisible()
  await expect(dialog.getByRole('option', { name: /Onboarding/ })).toBeVisible()
  await input.fill('pair with')
  await expect(dialog.getByRole('option', { name: /Onboarding/ })).toContainText('Pair with a teammate')
  await input.fill('process')
  await expect(dialog.getByText('Tags', { exact: true })).toBeVisible()
  await expect(dialog.getByRole('option', { name: /^#process/ })).toContainText('3 notes')
})

test(...item('palette.commands-prefix', '">" lists commands only'), async ({ page, ui }) => {
  await ui.open(NOTE)
  await page.getByRole('button', { name: /Search/ }).click()
  const dialog = page.getByRole('dialog', { name: 'Command palette' })
  await dialog.getByRole('combobox').fill('>')
  await expect(dialog.getByText('Commands', { exact: true })).toBeVisible()
  await expect(dialog.getByText('Recent', { exact: true })).toHaveCount(0)
  await expect(dialog.getByRole('option', { name: /Onboarding/ })).toHaveCount(0)
  await dialog.getByRole('combobox').fill('> theme')
  await expect(dialog.getByRole('option')).toHaveText([/Toggle theme/])
})

const COMMANDS = [/^New note/, /today.s daily note/i, /Toggle Markdown \/ Rendered/, /Open graph/, /Switch vault…/, /Toggle theme/,
  /Toggle linked notes panel/, /Open a note to the right…/, /Snapshot now/, /Open settings/, /Add vault…/]

// One item, three shapes no single app instance runs (README.md § Targets), so one test per
// part (owner decision, 2026-12-08): no lock, team, and a PIN lock ("Lock now", UI-8).
test(...item('palette.commands', 'solo, no lock: the command list, no Lock now, no Invite people…', { part: 'solo' }), async ({ page, ui }) => {
  await ui.open(NOTE, { mode: 'solo' })
  await expect(ui.title()).toBeVisible()
  await page.keyboard.press('ControlOrMeta+k')
  const dialog = page.getByRole('dialog', { name: 'Command palette' })
  await dialog.getByRole('combobox').fill('>')
  for (const name of COMMANDS)
    await expect(dialog.getByRole('option', { name })).toBeVisible()
  await expect(dialog.getByRole('option', { name: /Lock now/ })).toHaveCount(0)
  await expect(dialog.getByRole('option', { name: /Invite people/ })).toHaveCount(0)
})

test(...item('palette.commands', 'team admin: Invite people…, no Lock now', { part: 'team' }), async ({ page, ui }) => {
  await ui.open(NOTE, { mode: 'team' })
  await page.getByRole('button', { name: /Search/ }).click()
  const dialog = page.getByRole('dialog', { name: 'Command palette' })
  await dialog.getByRole('combobox').fill('>')
  for (const name of COMMANDS)
    await expect(dialog.getByRole('option', { name })).toBeVisible()
  await expect(dialog.getByRole('option', { name: /Invite people…/ })).toBeVisible()
  await expect(dialog.getByRole('option', { name: /Lock now/ })).toHaveCount(0)
})

test(...item('palette.commands', 'solo, PIN lock: Lock now', { part: 'pin' }), async ({ page, ui }) => {
  await ui.open(NOTE, { mode: 'solo', lock: 'pin' })
  await page.keyboard.type('123456')
  // The lock card has an h1 too: wait for the app behind it.
  await expect(ui.sidebar()).toBeVisible({ timeout: UNLOCK_TIMEOUT })
  await expect(ui.title()).toHaveText('Onboarding')
  await page.keyboard.press('ControlOrMeta+k')
  const dialog = page.getByRole('dialog', { name: 'Command palette' })
  await dialog.getByRole('combobox').fill('>')
  await expect(dialog.getByRole('option', { name: /Lock now/ })).toBeVisible()
})

test(...item('palette.quick-switcher', '⌘O quick switcher: notes only, "Create note …"', { mutates: true }), async ({ page, ui }) => {
  await ui.open(NOTE)
  await expect(ui.title()).toBeVisible()
  await page.keyboard.press('ControlOrMeta+o')
  const dialog = page.getByRole('dialog', { name: 'Jump to a note' })
  const input = dialog.getByRole('combobox')
  await input.fill('new')
  await expect(dialog.getByText('Commands', { exact: true })).toHaveCount(0)
  await input.fill('zzz idea')
  await expect(dialog.getByRole('option', { name: 'Create note “zzz idea”' })).toBeVisible()
  await input.press('Enter')
  await expect(ui.title()).toHaveText('zzz idea')
})

test(...item('palette.mobile', 'mobile: palette and quick switcher open as a bottom sheet, input under the results'), async ({ page, ui }) => {
  await page.setViewportSize({ width: 375, height: 812 })
  await ui.open(NOTE)
  await expect(ui.title()).toBeVisible()
  // Owner, 2026-12-07: on mobile the palette opens from the bottom, near the thumbs.
  for (const [key, name] of [['ControlOrMeta+k', 'Command palette'], ['ControlOrMeta+o', 'Jump to a note']]) {
    await page.keyboard.press(key)
    const dialog = page.getByRole('dialog', { name })
    const sheet = (await dialog.boundingBox())!
    expect(Math.abs(sheet.y + sheet.height - 812)).toBeLessThan(2)
    expect(sheet.width).toBeGreaterThan(370)
    const input = dialog.getByRole('combobox')
    await expect(input).toBeFocused()
    await expectNearBottom(input)
    expect((await input.boundingBox())!.y).toBeGreaterThan((await dialog.getByRole('option').first().boundingBox())!.y)
    await page.keyboard.press('Escape')
    await expect(dialog).toBeHidden()
  }
})

test(...item('palette.modes', 'vault mode and link mode', { mutates: true }), async ({ page, ui }) => {
  await ui.open(NOTE)
  await page.getByRole('button', { name: /Search/ }).click()
  await page.getByRole('dialog', { name: 'Command palette' }).getByRole('combobox').fill('> switch vault')
  await page.keyboard.press('Enter')
  const vaults = page.getByRole('dialog', { name: 'Switch to vault' })
  await expect(vaults.getByRole('option')).toHaveText([/Handbook/, /neomind/, /Archive/])
  await vaults.getByRole('option', { name: /neomind/ }).click()
  await expect(ui.title()).toHaveText('Agent memory')

  await ui.go(NOTE)
  await page.getByRole('button', { name: 'Add a block' }).click()
  await page.keyboard.type('/link')
  await page.keyboard.press('Enter')
  const link = page.getByRole('dialog', { name: 'Link to which note?' })
  await link.getByRole('combobox').fill('roadmap')
  await link.getByRole('option', { name: /^Roadmap/ }).click()
  await ui.title().click()
  await expect(ui.block('p').last().getByTestId('wikilink')).toHaveText('roadmap')
})

test(...item('palette.keyboard', '↑ ↓ ↵, ⌘↵ to the right, Esc returns focus, Tab stays inside, footer hints'), async ({ page, ui }) => {
  await ui.open(NOTE)
  const search = page.getByRole('button', { name: /Search/ })
  await search.focus()
  await page.keyboard.press('Enter')
  const dialog = page.getByRole('dialog', { name: 'Command palette' })
  const input = dialog.getByRole('combobox')
  await expect(input).toBeFocused()
  await expect(dialog).toContainText('navigate')
  await expect(dialog).toContainText('open to the right')
  await expect(dialog.getByRole('option').first()).toHaveAttribute('aria-selected', 'true')
  await page.keyboard.press('ArrowDown')
  await expect(dialog.getByRole('option').nth(1)).toHaveAttribute('aria-selected', 'true')
  await expect(input).toHaveAttribute('aria-activedescendant', /.+/)
  await page.keyboard.press('Tab')
  await expect(input).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(dialog).toBeHidden()
  await expect(search).toBeFocused()

  await page.keyboard.press('ControlOrMeta+k')
  await input.fill('release')
  await page.keyboard.press('ControlOrMeta+Enter')
  const panes = page.getByRole('main').getByRole('region')
  await expect(panes).toHaveCount(2)
  await expect(panes.nth(1)).toHaveAccessibleName('Release process')

  await page.keyboard.press('ControlOrMeta+k')
  // A phrase only the Roadmap note contains, so the first result is unambiguous.
  await input.fill('daily notes template')
  await page.keyboard.press('Enter')
  await expect(ui.title()).toHaveText('Roadmap')
})

test(...item('palette.tag-view', 'tag view: breadcrumb, #tag title, count, one row per note'), async ({ page, ui }) => {
  await ui.open('/v/handbook/tag/process')
  await expect(page.getByTestId('breadcrumb')).toHaveText(/Handbook\s*\/\s*Tags\s*\/\s*#process/)
  await expect(ui.title()).toHaveText('#process')
  const pageBox = page.getByTestId('page')
  await expect(pageBox.getByTestId('tag-chip').first()).toHaveText('#process')
  await expect(pageBox).toContainText('3 notes')
  const rows = pageBox.getByRole('link').filter({ hasText: '.md' })
  await expect(rows).toHaveCount(3)
  await expect(rows.first()).toContainText('Onboarding')
  await expect(rows.first()).toContainText('guides/onboarding.md')
  await expect(pageBox).toHaveCSS('text-align', /left|start/)
})
