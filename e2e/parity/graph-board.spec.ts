// Epic § Graph (UI-6) and § Boards (UI-7).
import type { Locator } from '@playwright/test'
import { effectiveOpacity, expect, expectNearBottom, expectSource, item, test } from './parity'

const PRIMARY = 'rgb(86, 69, 212)'
const fill = (node: Locator) => node.locator('circle').evaluate(c => getComputedStyle(c).fill)

test(...item('graph.global', 'global graph: size by links, labels, current note in primary, colour by'), async ({ page, ui }) => {
  await ui.open('/v/handbook/n/guides/onboarding')
  // The note is shown (so it is the vault's last note) before the graph opens.
  await expect(ui.title()).toHaveText('Onboarding')
  await ui.go('/v/handbook/graph')
  const svg = page.getByRole('img', { name: /^Graph of 10 notes/ })
  const nodes = svg.getByTestId('graph-node')
  await expect(nodes).toHaveCount(10)
  const onboarding = nodes.filter({ hasText: 'Onboarding' })
  const board = nodes.filter({ hasText: 'sprint-board' })
  expect((await onboarding.locator('circle').boundingBox())!.width).toBeGreaterThan((await board.locator('circle').boundingBox())!.width)
  expect(await fill(onboarding)).toBe(PRIMARY)

  const colour = page.getByRole('combobox', { name: 'Colour by' })
  await expect(colour.locator('option')).toHaveText(['Tag', 'Folder', 'None'])
  await colour.selectOption('none')
  expect(await fill(nodes.filter({ hasText: 'Roadmap' }))).toBe('rgb(93, 91, 84)')
  await colour.selectOption('folder')
  expect(await fill(nodes.filter({ hasText: 'Release process' }))).toBe(await fill(nodes.filter({ hasText: 'Writing style' })))
})

test(...item('graph.filters', 'filters: dim non-matches, tag, show orphans, help line'), async ({ page, ui }) => {
  await ui.open('/v/handbook/graph')
  const form = page.getByRole('form', { name: 'Graph filters' })
  const nodes = page.getByRole('img', { name: /^Graph of/ }).getByTestId('graph-node')
  await expect(form).toContainText('Click a node to open it')
  await form.getByLabel('Filter notes').fill('adr')
  await expect.poll(() => effectiveOpacity(nodes.filter({ hasText: 'Roadmap' }))).toBeLessThan(1)
  expect(await effectiveOpacity(nodes.filter({ hasText: 'ADR-001' }))).toBe(1)
  await form.getByLabel('Filter notes').fill('')

  // The 12 Handbook tags: frontmatter ones plus those written in bodies (#home, #ui, #team, #security).
  const tagOptions = form.getByRole('combobox', { name: 'Tag' }).locator('option:not([value=""])')
  await expect(tagOptions).toHaveCount(12)
  for (const name of ['home', 'ui', 'team', 'security'])
    await expect(tagOptions.filter({ hasText: new RegExp(`^\\s*${name}\\s*$`) })).toHaveCount(1)
  await form.getByRole('combobox', { name: 'Tag' }).selectOption('decision')
  await expect(nodes).toHaveCount(2)
  await form.getByRole('combobox', { name: 'Tag' }).selectOption('')
  await expect(nodes).toHaveCount(10)
  await form.getByRole('checkbox', { name: 'Show orphans' }).uncheck()
  await expect(nodes.filter({ hasText: 'sprint-board' })).toHaveCount(0)
})

test(...item('graph.zoom', 'zoom out / in / fit; hover highlights links; click opens'), async ({ page, ui }) => {
  await ui.open('/v/handbook/graph')
  const svg = page.getByRole('img', { name: /^Graph of/ })
  const box = () => svg.getAttribute('viewBox')
  const fit = await box()
  await page.getByRole('button', { name: 'Zoom in' }).click()
  await expect.poll(box).not.toBe(fit)
  await page.getByRole('button', { name: 'Zoom out' }).click()
  await page.getByRole('button', { name: 'Fit' }).click()
  await expect.poll(box).toBe(fit)

  const roadmap = svg.getByTestId('graph-node').filter({ hasText: 'Roadmap' })
  await roadmap.locator('circle').hover()
  const lit = await svg.locator('line').evaluateAll((ls, p) => ls.filter(l => getComputedStyle(l).stroke === p).length, PRIMARY)
  expect(lit).toBeGreaterThan(0)
  await roadmap.locator('circle').click()
  await expect(ui.title()).toHaveText('Roadmap')
})

test(...item('graph.list', 'keyboard alternative: linked notes list with link counts'), async ({ page, ui }) => {
  await ui.open('/v/handbook/graph')
  const list = page.getByRole('region', { name: 'Linked notes (keyboard alternative)' })
  await expect(list.getByRole('listitem')).toHaveCount(10)
  await expect(list.getByRole('listitem').filter({ hasText: 'Onboarding' })).toContainText(/\d+ links?/)
  await list.getByRole('link', { name: 'Onboarding' }).click()
  await expect(ui.title()).toHaveText('Onboarding')
})

test(...item('graph.local', 'local graph in the rail, click opens, "Open graph" link'), async ({ page, ui }) => {
  await ui.open('/v/handbook/n/guides/onboarding')
  const rail = page.getByRole('complementary', { name: 'Linked notes' })
  const local = rail.getByRole('img', { name: /^Local graph/ })
  await expect(local.getByTestId('graph-node')).toHaveCount(5)
  await local.getByTestId('graph-node').filter({ hasText: 'Roadmap' }).locator('circle').click()
  await expect(ui.title()).toHaveText('Roadmap')
  await page.getByRole('complementary', { name: 'Linked notes' }).getByRole('link', { name: 'Open graph' }).click()
  await expect(page.getByRole('img', { name: /^Graph of/ })).toBeVisible()
})

test(...item('graph.mobile', 'mobile: the filters panel stacks below the graph'), async ({ page, ui }) => {
  await page.setViewportSize({ width: 375, height: 812 })
  await ui.open('/v/handbook/graph')
  const form = (await page.getByRole('form', { name: 'Graph filters' }).boundingBox())!
  const svg = (await page.getByRole('img', { name: /^Graph of/ }).boundingBox())!
  // Owner, 2026-12-07: primary controls go at the bottom on mobile, near the thumbs.
  expect(form.y).toBeGreaterThanOrEqual(svg.y + svg.height - 1)
  expect(form.width).toBeGreaterThan(300)
})

test(...item('board.view', 'board: title, caption, columns with counts, cards with tags, done struck, Add card'), async ({ page, ui }) => {
  await ui.open('/v/handbook/n/sprint-board')
  await expect(ui.title()).toHaveText('sprint-board')
  await expect(page.getByTestId('page')).toContainText('Markdown file')
  for (const [col, n] of [['Todo', 2], ['Doing', 1], ['Done', 1]] as const) {
    const region = page.getByRole('region', { name: col, exact: true })
    await expect(region.getByRole('heading')).toHaveText(new RegExp(`${col}\\s*${n}`))
    await expect(region.getByTestId('board-card')).toHaveCount(n)
    await expect(region.getByRole('button', { name: 'Add card' })).toBeVisible()
  }
  await expect(page.getByTestId('board-card').filter({ hasText: 'Token management UI' }).getByTestId('tag-chip')).toHaveText('#ui')
  await expect(page.getByTestId('board-card').filter({ hasText: 'Lock screen' }).getByText('Lock screen')).toHaveCSS('text-decoration-line', 'line-through')
})

test(...item('board.toggle', 'top bar reads "Board | Markdown" (bottom bar on mobile); Markdown shows the file'), async ({ page, ui }) => {
  await page.setViewportSize({ width: 375, height: 812 })
  await ui.open('/v/handbook/n/sprint-board')
  const mode = page.getByRole('group', { name: 'Editor mode' })
  await expect(mode.getByRole('button')).toHaveText(['Board', 'Markdown'])
  // Owner, 2026-12-07: visible on mobile, in the bottom bar.
  await expectNearBottom(mode)
  await page.setViewportSize({ width: 1440, height: 900 })
  await mode.getByRole('button', { name: 'Markdown' }).click()
  const source = page.getByRole('textbox', { name: /Markdown source/ })
  await expectSource(source, /kanban-plugin: basic/)
  await expectSource(source, /## Todo\n- \[ \] Token management UI #ui/)
  // UI-7 regression: the board's Markdown view used to redirect back to /boards/ and loop.
  await page.reload()
  await expect(page).toHaveURL(/\/n\/sprint-board$/)
  await expectSource(source, /kanban-plugin: basic/)
  await mode.getByRole('button', { name: 'Board' }).click()
  await expect(page.getByRole('region', { name: 'Todo', exact: true }).getByTestId('board-card')).toHaveCount(2)
})
