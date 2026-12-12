// Epic § Note page (UI-5).
import { expect, expectNearBottom, item, paste, test, today } from './parity'

const NOTE = '/v/handbook/n/guides/onboarding'

test(...item('note.icon', 'page icon from the icon: key, above the title'), async ({ page, ui }) => {
  await ui.open(NOTE)
  const icon = page.getByTestId('page-icon')
  await expect(icon).toHaveText('👋')
  expect((await icon.boundingBox())!.y).toBeLessThan((await ui.title().boundingBox())!.y)
})

test(...item('note.title', 'editable title; Enter goes to the first block; renaming updates the # heading', { mutates: true }), async ({ page, ui }) => {
  await ui.open(NOTE)
  const title = ui.title()
  await title.click()
  await page.keyboard.press('End')
  await page.keyboard.type(' guide')
  await page.keyboard.press('Enter')
  await expect(page.getByTestId('block-text').first()).toBeFocused()
  await page.getByRole('group', { name: 'Editor mode' }).getByRole('button', { name: 'Markdown' }).click()
  await expect(page.getByRole('textbox', { name: /Markdown source/ })).toHaveValue(/^# Onboarding guide$/m)
})

test(...item('note.properties', 'properties: toggle, frontmatter rows, tag chips to the tag view, path, Add property'), async ({ page, ui }) => {
  await ui.open(NOTE)
  const props = page.getByTestId('properties')
  await expect(props).toContainText('status')
  await expect(props).toContainText('draft')
  await expect(props).toContainText('owner')
  await expect(props.getByTestId('tag-chip')).toHaveText(['#people', '#process'])
  await expect(props).toContainText('guides/onboarding.md')
  await expect(page.getByRole('button', { name: 'Add property' })).toBeVisible()
  const toggle = page.getByRole('button', { name: 'Properties' })
  await expect(toggle).toHaveAttribute('aria-expanded', 'true')
  await toggle.click()
  await expect(props).toBeHidden()
  await page.getByRole('button', { name: 'Properties' }).click()
  await props.getByTestId('tag-chip').filter({ hasText: '#people' }).click()
  await expect(ui.title()).toHaveText('#people')
})

test(...item('note.blocks', 'paragraph, headings, bulleted, numbered, to-do (done struck), quote, divider', { mutates: true }), async ({ page, ui }) => {
  await ui.open(NOTE)
  await expect(ui.block('p', 'Welcome to the team')).toBeVisible()
  await expect(ui.block('h2')).toHaveText(['First week', 'Tools'])
  await expect(ui.block('task')).toHaveCount(3)
  await expect(ui.block('quote')).toContainText('Tip: press')

  await ui.go('/v/handbook/n/roadmap')
  const done = ui.block('task', 'Rust core front door')
  await expect(done.getByRole('checkbox')).toBeChecked()
  await expect(done.getByTestId('block-text')).toHaveCSS('text-decoration-line', 'line-through')
  const open = ui.block('task', 'UI redesign')
  await open.getByRole('checkbox').check()
  await expect(open.getByTestId('block-text')).toHaveCSS('text-decoration-line', 'line-through')

  await ui.go('/v/handbook/n/guides/release-process')
  await expect(ui.block('ol')).toHaveText(['Freeze the branch', 'Run the checks', 'Tag and publish'])
  await ui.go('/v/handbook/n/index')
  await expect(ui.block('ul')).toHaveCount(3)
  await ui.blockText('p', 'Start here').click()
  await page.keyboard.press('Enter')
  await page.keyboard.type('---')
  await ui.title().click()
  await expect(ui.block('hr')).toHaveCount(1)
})

test(...item('note.inline', 'wikilinks (resolved / unresolved creates), #tags, code, bold, italic', { mutates: true }), async ({ page, ui }) => {
  await ui.open(NOTE)
  const welcome = ui.block('p', 'Welcome to the team')
  const resolved = welcome.getByTestId('wikilink')
  await expect(resolved).toHaveText('roadmap')
  await expect(resolved).toHaveCSS('color', 'rgb(0, 117, 222)')
  const unresolved = welcome.getByTestId('wikilink-unresolved')
  await expect(unresolved).toHaveText('glossary')
  await expect(unresolved).toHaveCSS('text-decoration-style', 'dashed')
  const tools = ui.block('p', 'We write notes')
  await expect(tools.getByTestId('tag-chip')).toHaveText('#process')
  await expect(tools.locator('code')).toHaveText('[[note]]')

  await page.getByRole('button', { name: 'Add a block' }).click()
  await page.keyboard.type('**bold** and *slanted*')
  await ui.title().click()
  await expect(ui.block('p').last().locator('strong')).toHaveText('bold')
  await expect(ui.block('p').last().locator('em')).toHaveText('slanted')

  await resolved.click()
  await expect(ui.title()).toHaveText('Roadmap')
  await ui.go(NOTE)
  await ui.block('p', 'Welcome to the team').getByTestId('wikilink-unresolved').click()
  await expect(ui.title()).toHaveText('glossary')
})

test(...item('note.live-preview', 'the focused block shows its Markdown line; the prefix sets the type', { mutates: true }), async ({ page, ui }) => {
  await ui.open(NOTE)
  const heading = ui.blockText('h2', 'First week')
  await heading.click()
  await expect(heading).toHaveText('## First week')
  await page.keyboard.press('Home')
  for (let i = 0; i < 3; i++) await page.keyboard.press('Delete')
  await ui.title().click()
  await expect(ui.block('p', 'First week')).toBeVisible()
  await expect(ui.block('h2')).toHaveText(['Tools'])
  await ui.blockText('p', 'First week').click()
  await page.keyboard.press('Home')
  await page.keyboard.type('> ')
  await ui.title().click()
  await expect(ui.block('quote', 'First week')).toBeVisible()
})

test(...item('note.slash', 'slash menu: block list, filter, ↑ ↓ ↵ Esc, Tab closes', { mutates: true }), async ({ page, ui }) => {
  await ui.open(NOTE)
  await page.getByRole('button', { name: 'Add a block' }).click()
  await page.keyboard.type('/')
  const menu = page.getByRole('listbox', { name: 'Insert block' })
  await expect(menu.getByRole('option')).toHaveText([/^Text/, /^Heading 1/, /^Heading 2/, /^Heading 3/, /^Bulleted list/, /^Numbered list/,
    /^To-do/, /^Quote/, /^Divider/, /^Link to note/, /^Today.s date/])
  await page.keyboard.press('Escape')
  await expect(menu).toBeHidden()
  await page.keyboard.press('Backspace')
  await page.keyboard.type('/head')
  await expect(menu.getByRole('option')).toHaveText([/^Heading 1/, /^Heading 2/, /^Heading 3/])
  await page.keyboard.press('ArrowDown')
  await expect(menu.getByRole('option').nth(1)).toHaveAttribute('aria-selected', 'true')
  await page.keyboard.press('Enter')
  await expect(menu).toBeHidden()
  await expect(ui.block('h2')).toHaveCount(3)

  await page.getByRole('button', { name: 'Add a block' }).click()
  await page.keyboard.type('/')
  await expect(menu).toBeVisible()
  await page.keyboard.press('Tab')
  await expect(menu).toBeHidden()
})

test(...item('note.block-handle', 'block handle and ⌘/: Turn into + Delete block', { mutates: true }), async ({ page, ui }) => {
  await ui.open(NOTE)
  const block = ui.block('p', 'Welcome to the team')
  await block.hover()
  await block.getByRole('button', { name: 'Block actions' }).click()
  const menu = page.getByRole('listbox', { name: 'Turn into' })
  await expect(menu.getByRole('option', { name: 'Delete block' })).toBeVisible()
  await menu.getByRole('option', { name: /^Quote/ }).click()
  await expect(ui.block('quote', 'Welcome to the team')).toBeVisible()

  await ui.blockText('p', 'We write notes').click()
  await page.keyboard.press('ControlOrMeta+/')
  await expect(menu).toBeVisible()
  await menu.getByRole('option', { name: 'Delete block' }).click()
  await expect(ui.block('p', 'We write notes')).toHaveCount(0)
})

test(...item('note.editing-keys', 'Enter splits / continues lists, Backspace removes, arrows move, paste as plain text', { mutates: true }), async ({ page, ui }) => {
  await ui.open(NOTE)
  const blocks = page.locator('[data-testid^="block-"]:not([data-testid="block-text"])')
  await expect(blocks).toHaveCount(8)
  await ui.blockText('task', 'Ship one small fix').click()
  await page.keyboard.press('Enter')
  await expect(ui.block('task')).toHaveCount(4)
  await page.keyboard.press('Enter')
  await expect(ui.block('task')).toHaveCount(3)
  await expect(blocks).toHaveCount(9)
  await page.keyboard.press('Backspace')
  await expect(blocks).toHaveCount(8)
  // Put the caret inside the text, at its end, before leaving by the bottom edge.
  await page.keyboard.press('ArrowLeft')
  await page.keyboard.press('ArrowRight')
  await page.keyboard.press('ArrowDown')
  await expect(ui.blockText('h2', 'Tools')).toBeFocused()
  await page.keyboard.press('ArrowUp')
  await expect(ui.blockText('task', 'Ship one small fix')).toBeFocused()

  await page.getByRole('button', { name: 'Add a block' }).click()
  await paste(page.locator(':focus'), 'plain words', '<b>rich</b> words')
  await expect(ui.block('p').last()).toContainText('plain words')
  await expect(ui.block('p').last().locator('b, strong')).toHaveCount(0)
})

test(...item('note.placeholder', 'placeholder on the focused empty block; Add a block button'), async ({ page, ui }) => {
  await ui.open(NOTE)
  await page.getByRole('button', { name: 'Add a block' }).click()
  const empty = page.locator(':focus')
  await expect(empty).toHaveText('')
  const shown = await empty.evaluate(e => getComputedStyle(e, '::before').content + (e.getAttribute('aria-placeholder') ?? '') + (e.getAttribute('data-placeholder') ?? ''))
  // The placeholder may be a ::before attr() or an attribute; either way it names "/".
  const ph = shown.includes('attr(') ? await empty.getAttribute('data-ph') : shown
  expect(ph).toMatch(/Type .\/. for commands/)
})

test(...item('note.markdown-mode', 'Markdown mode: whole file in a monospace editor, file path under it'), async ({ page, ui }) => {
  await ui.open(NOTE)
  await page.getByRole('group', { name: 'Editor mode' }).getByRole('button', { name: 'Markdown' }).click()
  const src = page.getByRole('textbox', { name: /Markdown source/ })
  await expect(src).toHaveValue(/^---\nicon: 👋\ntags: \[people, process\]/)
  await expect(src).toHaveValue(/# Onboarding/)
  expect(await src.evaluate(e => getComputedStyle(e).fontFamily)).toMatch(/mono|Menlo|Consolas/i)
  await expect(page.getByTestId('page')).toContainText('guides/onboarding.md')
})

test(...item('note.view-toggle', 'Rendered / Markdown control in the top bar (⌘⇧M), remembered; in the bottom bar on mobile'), async ({ page, ui }) => {
  await ui.open(NOTE)
  const mode = page.getByRole('group', { name: 'Editor mode' })
  // The app reads keys once it has loaded (the prototype is there at once).
  await expect(mode).toBeVisible()
  await page.keyboard.press('ControlOrMeta+Shift+M')
  await expect(mode.getByRole('button', { name: 'Markdown' })).toHaveAttribute('aria-pressed', 'true')
  await page.reload()
  await expect(page.getByRole('group', { name: 'Editor mode' }).getByRole('button', { name: 'Markdown' })).toHaveAttribute('aria-pressed', 'true')
  await page.getByRole('group', { name: 'Editor mode' }).getByRole('button', { name: 'Rendered' }).click()
  await expect(ui.title()).toHaveText('Onboarding')

  // Owner, 2026-12-07: visible on mobile, in the bottom bar.
  await page.setViewportSize({ width: 375, height: 812 })
  await expect(mode).toBeVisible()
  await expectNearBottom(mode)
  await mode.getByRole('button', { name: 'Markdown' }).click()
  await expect(page.getByRole('textbox', { name: /Markdown source/ })).toBeVisible()
})

test(...item('note.save-state', 'save state: "Saving…" then "Saved" with a dot', { mutates: true }), async ({ page, ui }) => {
  await ui.open(NOTE)
  const state = page.getByTestId('save-state')
  await expect(state).toHaveText('Saved')
  await ui.blockText('p', 'Welcome to the team').click()
  await page.keyboard.type(' More.')
  await expect(state).toHaveText('Saving…')
  await expect(state).toHaveText('Saved')
})

test(...item('note.read-only', 'read-only vault: no editing, no New note, badge'), async ({ page, ui }) => {
  await ui.open('/v/archive/n/index', { mode: 'team', user: 'linus' })
  await expect(ui.title()).toHaveText('Archive')
  await expect(ui.title()).not.toHaveAttribute('contenteditable', 'true')
  await expect(page.locator('main [contenteditable="true"]')).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'New note' })).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Add a note to the root' })).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Add a block' })).toHaveCount(0)
  await expect(page.getByRole('main').getByText('Read-only', { exact: true })).toBeVisible()
})

test(...item('note.rail-tabs', 'right rail: Backlinks with context, Outgoing (create unresolved), Outline jumps', { mutates: true }), async ({ page, ui }) => {
  await ui.open(NOTE)
  const rail = page.getByRole('complementary', { name: 'Linked notes' })
  const tabs = rail.getByRole('tablist', { name: 'Linked notes' })
  await expect(tabs.getByRole('tab')).toHaveText([/Backlinks\s*5/, /Outgoing\s*2/, /Outline/])
  await expect(rail.getByRole('link', { name: /^Ada/ })).toContainText('Owns guides/onboarding')

  await tabs.getByRole('tab', { name: /Outline/ }).click()
  await rail.getByRole('link', { name: 'Tools' }).click()
  await expect(ui.blockText('h2', 'Tools')).toBeFocused()

  await tabs.getByRole('tab', { name: /Outgoing/ }).click()
  await expect(rail.getByRole('link', { name: /Roadmap/ })).toBeVisible()
  const create = rail.getByRole('link', { name: /glossary/ })
  await expect(create).toContainText('click to create')
  await create.click()
  await expect(ui.title()).toHaveText('glossary')
})

test(...item('note.rail-toggle', 'rail toggle; below 1280px the rail sits under the note'), async ({ page, ui }) => {
  await ui.open(NOTE)
  const rail = page.getByRole('complementary', { name: 'Linked notes' })
  const toggle = page.getByRole('button', { name: 'Linked notes panel' })
  await expect(toggle).toHaveAttribute('aria-pressed', 'true')
  await toggle.click()
  await expect(rail).toBeHidden()
  await page.getByRole('button', { name: 'Linked notes panel' }).click()
  await expect(rail).toBeVisible()

  await page.setViewportSize({ width: 1024, height: 900 })
  const r = (await rail.boundingBox())!
  const note = (await page.getByTestId('page').boundingBox())!
  expect(r.y).toBeGreaterThanOrEqual(note.y + note.height - 1)
  expect(r.width).toBeGreaterThan(500)
})

test(...item('note.daily', 'Today\'s note creates journal/YYYY-MM-DD.md with the journal tag', { mutates: true }), async ({ page, ui }) => {
  await ui.open(NOTE)
  await ui.sidebar().getByRole('button', { name: /Today.s note/ }).click()
  await expect(ui.title()).toHaveText(today())
  await expect(page.getByTestId('breadcrumb')).toHaveText(new RegExp(`journal\\s*/\\s*${today()}`))
  await expect(page.getByTestId('properties').getByTestId('tag-chip')).toHaveText(['#journal'])
  // The Foam-template branch (.foam/templates/daily-note.md) is not in the prototype fixture: see README.
})

test(...item('note.width', 'note width setting (Readable 720px / Full width) honoured'), async ({ page, ui }) => {
  // Wide enough that "Full width" would exceed the 720px readable column.
  await page.setViewportSize({ width: 1920, height: 1000 })
  await ui.open('/settings/appearance')
  const width = page.getByRole('radiogroup', { name: 'Note width' })
  await expect(width.getByRole('radio', { name: 'Readable' })).toBeChecked()
  await width.getByRole('radio', { name: 'Full width' }).check()
  await expect(width.getByRole('radio', { name: 'Readable' })).not.toBeChecked()
  await width.getByRole('radio', { name: 'Readable' }).check()
  await ui.go(NOTE)
  expect(Math.round((await ui.title().boundingBox())!.width)).toBe(720)
  if (ui.target === 'app') {
    // Prototype gap: its Note width radio is not wired to the note column.
    await ui.go('/settings/appearance')
    await page.getByRole('radiogroup', { name: 'Note width' }).getByRole('radio', { name: 'Full width' }).check()
    await ui.go(NOTE)
    expect((await ui.title().boundingBox())!.width).toBeGreaterThan(720)
  }
})
