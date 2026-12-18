// Epic § App shell (UI-3).
import { effectiveOpacity, expect, expectNearBottom, item, test, UNLOCK_TIMEOUT } from './parity'

const NOTE = '/v/handbook/n/guides/onboarding'

test(...item('shell.a11y', 'skip link, landmarks, route changes announced'), async ({ page, ui }) => {
  await ui.open(NOTE)
  await expect(ui.title()).toBeVisible()
  await page.keyboard.press('Tab')
  await expect(page.getByRole('link', { name: 'Skip to content' })).toBeFocused()
  await expect(ui.sidebar()).toBeVisible()
  await expect(page.getByRole('main')).toBeVisible()
  await expect(page.getByRole('complementary', { name: 'Linked notes' })).toBeVisible()
  await ui.sidebar().getByRole('link', { name: 'Roadmap' }).first().click()
  await expect(page.locator('[aria-live]').filter({ hasText: 'Roadmap' })).toHaveCount(1)
})

test(...item('shell.vault-button', 'vault button: letter avatar, name, chevron'), async ({ page, ui }) => {
  await ui.open(NOTE)
  const btn = page.getByRole('button', { name: /Vault: Handbook/ })
  await expect(btn).toContainText('Handbook')
  await expect(btn.getByTestId('vault-avatar')).toHaveText('H')
  await expect(btn).toHaveAttribute('aria-haspopup', 'menu')
})

test(...item('shell.vault-menu', 'vault menu: vaults with ✓ and hints, add, settings; last note per vault'), async ({ page, ui }) => {
  // Owner decision (2026-12-08): admins own every vault on the app (R5a), so the prototype's
  // viewer is split: an admin part (Ada) and a member part (Linus, Archive read).
  await ui.open(NOTE, { mode: 'team' })
  const btn = page.getByRole('button', { name: /Vault: Handbook/ })
  await btn.click()
  const menu = page.getByRole('menu', { name: 'Switch vault' })
  await expect(menu.getByText('Vaults', { exact: true })).toBeVisible()
  await expect(menu.getByRole('menuitem', { name: /Handbook.*✓/ })).toBeVisible()
  await expect(menu.getByRole('menuitem', { name: /Archive/ })).toBeVisible()
  await expect(menu.getByRole('menuitem', { name: /neomind/ })).toBeVisible()
  await expect(menu.getByRole('menuitem', { name: 'Add vault…' })).toBeVisible()
  await expect(menu.getByRole('menuitem', { name: 'Vault settings' })).toBeVisible()
  await menu.getByRole('menuitem', { name: /neomind/ }).click()
  await expect(ui.title()).toHaveText('Agent memory')
  await page.getByRole('button', { name: /Vault: neomind/ }).click()
  await page.getByRole('menuitem', { name: /Handbook/ }).click()
  await expect(ui.title()).toHaveText('Onboarding')

  await ui.open(NOTE, { mode: 'team', user: 'linus' })
  await page.getByRole('button', { name: /Vault: Handbook/ }).click()
  await expect(page.getByRole('menu', { name: 'Switch vault' }).getByRole('menuitem', { name: /Archive.*read-only/ })).toBeVisible()
})

test(...item('shell.sidebar-rows', 'Search (⌘K), New note (not on read-only), Today\'s note, Graph'), async ({ page, ui }) => {
  await ui.open(NOTE, { mode: 'team', user: 'linus' })
  const sb = ui.sidebar()
  await expect(sb.getByRole('button', { name: /Search/ })).toContainText(/K$/)
  await expect(sb.getByRole('button', { name: 'New note' }).first()).toBeVisible()
  await expect(sb.getByRole('button', { name: /Today.s note/ })).toBeVisible()
  const graph = sb.getByRole('link', { name: 'Graph' })
  await graph.click()
  await expect(graph).toHaveAttribute('aria-current', 'page')
  await ui.go('/v/archive/n/index')
  await expect(ui.title()).toHaveText('Archive')
  await expect(sb.getByRole('button', { name: 'New note' })).toHaveCount(0)
  await expect(sb.getByRole('button', { name: 'Add a note to the root' })).toHaveCount(0)
})

test(...item('shell.pinned', 'Pinned section'), async ({ ui }) => {
  await ui.open(NOTE)
  const pinned = ui.sidebar().getByTestId('sb-pinned')
  await expect(pinned).toContainText('Pinned')
  await expect(pinned.getByRole('link', { name: 'Handbook' })).toBeVisible()
  await expect(pinned.getByRole('link', { name: 'Roadmap' })).toBeVisible()
})

test(...item('shell.tree', 'file tree: folders, notes, indentation, expanded state, path auto-expanded'), async ({ page, ui }) => {
  await ui.open('/v/handbook/n/journal/2026-12-06')
  const tree = ui.sidebar().getByTestId('sb-notes')
  // The app's "+" is "Add a note to the root" (#258); the prototype's stays "New note".
  await expect(tree.getByRole('button', { name: /^(New note|Add a note to the root)$/ })).toBeVisible()
  // Exact: on the app a folder row also has its `⋯` "More actions for <folder>" (PRD-047 M2).
  await expect(tree.getByRole('button', { name: 'journal', exact: true })).toHaveAttribute('aria-expanded', 'true')
  const note = tree.getByRole('link', { name: '2026-12-06' })
  await expect(note).toHaveAttribute('aria-current', 'page')
  const decisions = tree.getByRole('button', { name: 'decisions', exact: true })
  await expect(decisions).toHaveAttribute('aria-expanded', 'false')
  await decisions.click()
  await expect(decisions).toHaveAttribute('aria-expanded', 'true')
  const child = tree.getByRole('link', { name: /ADR-001/ })
  expect((await child.boundingBox())!.x).toBeGreaterThan((await decisions.boundingBox())!.x)
  await tree.getByRole('link', { name: 'Roadmap' }).click()
  await expect(ui.title()).toHaveText('Roadmap')
  await expect(decisions).toHaveAttribute('aria-expanded', 'true')
  await expect(page.getByTestId('sb-notes').getByRole('link', { name: 'Roadmap' })).toHaveAttribute('aria-current', 'page')
})

test(...item('shell.row-menu', 'row ⋯ menu on hover and focus; rename refuses existing; delete confirms', { mutates: true }), async ({ page, ui }) => {
  await ui.open(NOTE)
  const tree = ui.sidebar().getByTestId('sb-notes')
  const more = tree.getByRole('button', { name: 'More actions for Roadmap' })
  expect(await effectiveOpacity(more)).toBe(0)
  await tree.getByRole('link', { name: 'Roadmap' }).focus()
  expect(await effectiveOpacity(more)).toBe(1)
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur())
  await tree.getByRole('link', { name: 'Roadmap' }).hover()
  expect(await effectiveOpacity(more)).toBe(1)

  await more.click()
  const menu = page.getByRole('menu', { name: /Roadmap/ })
  for (const label of ['Open in new tab', 'Open to the right', 'Copy link', 'Show Markdown', 'Rename…', 'Delete…'])
    await expect(menu.getByRole('menuitem', { name: label })).toBeVisible()
  await menu.getByRole('menuitem', { name: 'Rename…' }).click()
  // The prototype renames by file path; the app by name only, in the same folder (PRD-047 Q3).
  const path = page.getByRole('dialog', { name: 'Rename note' }).getByLabel(/^(File path|Name)$/)
  await path.fill('index')
  await path.press('Enter')
  await expect(path).toHaveAccessibleDescription(/already (exists|in)/)
  await page.keyboard.press('Escape')

  await more.click()
  await page.getByRole('menuitem', { name: 'Delete…' }).click()
  const confirm = page.getByRole('dialog', { name: /Delete .*Roadmap/ })
  await confirm.getByRole('button', { name: 'Delete' }).click()
  await expect(tree.getByRole('link', { name: 'Roadmap' })).toHaveCount(0)
})

test(...item('shell.tags', 'Tags section: dot, name, count; current tag highlighted'), async ({ ui }) => {
  await ui.open('/v/handbook/tag/process')
  const tags = ui.sidebar().getByTestId('sb-tags')
  const row = tags.getByRole('link', { name: /^process\s*3$/ })
  await expect(row).toHaveAttribute('aria-current', 'page')
  await expect(tags.getByRole('link', { name: /^decision\s*2$/ })).not.toHaveAttribute('aria-current', 'page')
})

test(...item('shell.footer', 'footer: Settings, theme toggle, Lock when set, snapshot status'), async ({ page, ui }) => {
  await ui.open(NOTE, { mode: 'solo', lock: 'pin' })
  await page.keyboard.type('123456')
  const sb = ui.sidebar()
  await expect(sb.getByRole('link', { name: 'Settings' })).toBeVisible({ timeout: UNLOCK_TIMEOUT })
  await expect(sb.getByRole('button', { name: 'Dark theme' })).toBeVisible()
  await expect(sb.getByRole('button', { name: 'Lock' })).toBeVisible()
  const status = sb.getByTestId('snapshot-status')
  await expect(status).toContainText(/Snapshot|Modified, not synced/)
  // PRD-053 R2 a: with Git on and the owner writing, the row is the sync-now button; one click
  // saves a snapshot (a second one within the gap shows the wait, no error).
  if (await status.evaluate(el => el.tagName) === 'BUTTON') {
    await expect(status).toHaveAccessibleName(/Sync now/)
    await status.click()
    await expect(status).toContainText('Snapshot saved')
    await status.click()
    await expect(status).toContainText(/Try again in \d+ s|Snapshot saved/)
  }
  await sb.getByRole('button', { name: 'Lock' }).click()
  await expect(page.getByRole('heading', { name: 'Unlock FluffMind' })).toBeVisible()
})

test(...item('shell.topbar', 'top bar: sidebar toggle (⌘\\), tab strip, note ⋯ menu'), async ({ page, ui }) => {
  await ui.open(NOTE)
  const toggle = page.getByRole('button', { name: /^Sidebar/ })
  await expect(toggle).toHaveAttribute('aria-pressed', 'true')
  await toggle.click()
  await expect(ui.sidebar()).toBeHidden()
  await page.keyboard.press('ControlOrMeta+\\')
  await expect(ui.sidebar()).toBeVisible()
  await expect(page.getByRole('navigation', { name: 'Open notes' })).toBeVisible()
  await page.getByRole('button', { name: 'Note actions' }).click()
  const menu = page.getByRole('menu', { name: /Onboarding/ })
  for (const label of ['Open in new tab', 'Open to the right', 'Copy link', 'Show Markdown', 'Rename…', 'Delete…'])
    await expect(menu.getByRole('menuitem', { name: label })).toBeVisible()
})

test(...item('shell.tabs', 'tabs: one per note, close, ⌘-click new tab, kept per vault'), async ({ page, ui }) => {
  await ui.open(NOTE)
  const tabs = page.getByRole('navigation', { name: 'Open notes' })
  await expect(tabs.getByRole('link')).toHaveCount(1)
  await ui.sidebar().getByTestId('sb-notes').getByRole('link', { name: 'Roadmap' }).click({ modifiers: ['ControlOrMeta'] })
  await expect(tabs.getByRole('link')).toHaveCount(2)
  await expect(tabs.getByRole('link', { name: 'Roadmap' })).toHaveAttribute('aria-current', 'page')

  await ui.go('/v/neomind/n/memory/index')
  await expect(tabs.getByRole('link')).toHaveText(['Agent memory'])
  await ui.go('/v/handbook/n/roadmap')
  await expect(tabs.getByRole('link')).toHaveText(['Onboarding', 'Roadmap'])
  // Both targets: tabs survive leaving the notes for another page.
  await ui.go('/settings/appearance')
  await ui.go('/v/handbook/n/roadmap')
  await expect(tabs.getByRole('link')).toHaveText(['Onboarding', 'Roadmap'])
  if (ui.target === 'app') {
    // Prototype gap: its tabs live in memory; the app keeps them in localStorage (PRD-044 decision 5).
    await page.reload()
    await expect(tabs.getByRole('link')).toHaveText(['Onboarding', 'Roadmap'])
  }
  await tabs.getByRole('button', { name: 'Close Roadmap' }).click()
  await expect(tabs.getByRole('link')).toHaveText(['Onboarding'])
})

test(...item('shell.split', 'split: button, Alt-click, menu; right pane links; one note never twice'), async ({ page, ui }) => {
  await ui.open(NOTE)
  const panes = page.getByRole('main').getByRole('region')
  await page.getByRole('button', { name: 'Split view' }).click()
  await expect(panes).toHaveCount(2)
  await page.getByRole('button', { name: 'Close right pane' }).click()
  await expect(panes).toHaveCount(1)

  await ui.sidebar().getByTestId('sb-notes').getByRole('link', { name: 'Roadmap' }).click({ modifiers: ['Alt'] })
  await expect(panes).toHaveCount(2)
  await expect(panes.nth(1)).toHaveAccessibleName('Roadmap')
  await panes.nth(1).getByTestId('wikilink').filter({ hasText: /onboarding/ }).first().click()
  await expect(panes.nth(1)).toHaveAccessibleName('Roadmap')
  await panes.nth(1).getByTestId('wikilink').filter({ hasText: /adr-002/ }).click()
  await expect(panes.nth(1)).toHaveAccessibleName(/ADR-002/)
  await expect(panes.nth(0)).toHaveAccessibleName('Onboarding')

  await page.getByRole('button', { name: 'Close right pane' }).click()
  await page.getByRole('button', { name: 'Note actions' }).click()
  await page.getByRole('menuitem', { name: 'Open to the right' }).click()
  await expect(panes).toHaveCount(1)
  await expect(page.getByRole('status')).toContainText(/Already open/)
})

test(...item('shell.pane-header', 'pane header: breadcrumb, Read-only badge'), async ({ page, ui }) => {
  await ui.open(NOTE, { mode: 'team', user: 'linus' })
  await expect(page.getByTestId('breadcrumb')).toHaveText(/Handbook\s*\/\s*guides\s*\/\s*Onboarding/)
  await expect(page.getByRole('main').getByText('Read-only', { exact: true })).toHaveCount(0)
  await ui.go('/v/archive/n/2025/retro')
  await expect(page.getByTestId('breadcrumb')).toHaveText(/Archive\s*\/\s*2025\s*\/\s*2025 retro/)
  await expect(page.getByRole('main').getByText('Read-only', { exact: true })).toBeVisible()
})

test(...item('shell.mobile', 'mobile: bottom bar (☰, ⋯), drawer rows at the bottom, scrim, Esc/scrim close, no tabs/split, title on top, 44px targets'), async ({ page, ui }) => {
  await page.setViewportSize({ width: 375, height: 812 })
  await ui.open(NOTE)
  const open = page.getByRole('button', { name: 'Open sidebar' })
  await expect(ui.sidebar()).toBeHidden()
  await expect(page.getByRole('navigation', { name: 'Open notes' })).toBeHidden()
  await expect(page.getByRole('button', { name: 'Split view' })).toBeHidden()
  await expect(page.getByTestId('mobile-title')).toHaveText('Onboarding')
  const box = (await open.boundingBox())!
  expect(box.width).toBeGreaterThanOrEqual(44)
  expect(box.height).toBeGreaterThanOrEqual(44)
  // Owner, 2026-12-07: ☰ and the note ⋯ in a bar at the bottom; the top keeps only the title.
  await expectNearBottom(open)
  await expectNearBottom(page.getByRole('button', { name: 'Note actions' }))
  expect((await page.getByTestId('mobile-title').boundingBox())!.y).toBeLessThan(100)

  await open.click()
  await expect(ui.sidebar()).toBeVisible()
  // Drawer: Search, New note, Today's note, Graph sit under the tree, in the lower half.
  // (The tree scrolls above them, so its box can run past them.)
  const notes = (await ui.sidebar().getByTestId('sb-notes').boundingBox())!
  const actions = ui.sidebar().getByTestId('sb-actions')
  await expect(actions.getByRole('button')).toHaveText([/^Search/, 'New note', /^Today.s note$/])
  for (const row of [actions.getByRole('button', { name: /^Search/ }), actions.getByRole('link', { name: 'Graph' })]) {
    const b = (await row.boundingBox())!
    expect(b.y).toBeGreaterThan(notes.y)
    expect(b.y).toBeGreaterThan(812 / 2)
  }
  await page.keyboard.press('Escape')
  await expect(ui.sidebar()).toBeHidden()
  await expect(page.getByRole('button', { name: 'Open sidebar' })).toBeFocused()

  await page.getByRole('button', { name: 'Open sidebar' }).click()
  await page.mouse.click(355, 400)
  await expect(ui.sidebar()).toBeHidden()
  await expect(page.getByRole('button', { name: 'Open sidebar' })).toBeFocused()
})

test(...item('shell.page-container', 'one page container, left-aligned; the board has no max width'), async ({ page, ui }) => {
  await ui.open(NOTE)
  const widths: string[] = []
  for (const path of [NOTE, '/v/handbook/tag/process', '/v/handbook/n/nope']) {
    await ui.go(path)
    const container = page.getByTestId('page')
    await expect(container).toBeVisible()
    widths.push(await container.evaluate(e => getComputedStyle(e).maxWidth))
    expect(['left', 'start']).toContain(await container.evaluate(e => getComputedStyle(e).textAlign))
    await expect(page.getByTestId('breadcrumb')).toBeVisible()
  }
  expect(new Set(widths).size).toBe(1)
  expect(widths[0]).not.toBe('none')

  await ui.go('/v/handbook/n/sprint-board')
  const board = page.getByTestId('page')
  await expect(board).toHaveCSS('max-width', 'none')
})

test(...item('shell.missing-note', 'missing note: empty state with "Create it"', { mutates: true }), async ({ page, ui }) => {
  await ui.open('/v/handbook/n/nope')
  const empty = page.getByTestId('page').getByTestId('empty-state')
  await expect(empty.getByRole('heading', { name: 'This note does not exist' })).toBeVisible()
  await empty.getByRole('button', { name: 'Create it' }).click()
  await expect(ui.title()).toHaveText('nope')
})

test(...item('shell.root-route', '/ opens the vault\'s last note, or its index'), async ({ page, ui }) => {
  await ui.open('/')
  await expect(ui.title()).toHaveText('Handbook')
  await expect(page).toHaveURL(/\/v\/handbook\/n\/index$/)
  await ui.go('/v/handbook/n/roadmap')
  await expect(ui.title()).toHaveText('Roadmap')
  await ui.go('/')
  await expect(ui.title()).toHaveText('Roadmap')
})
