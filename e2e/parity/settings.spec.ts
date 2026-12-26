// Epic § Settings (UI-9).
import { expect, expectNearBottom, item, test, UNLOCK_TIMEOUT } from './parity'

const TEAM_TABS = ['Members', 'Teams', 'Vault access', 'Invitations']

// Owner decision (2026-12-08): no single app instance runs a team page and a solo page, so the
// item is one test per shape (README.md § Targets), as palette.commands.
test(...item('settings.layout', 'team: section list + pane, Team listed; horizontal strip at the bottom on mobile', { part: 'team' }), async ({ page, ui }) => {
  await ui.open('/settings/appearance', { mode: 'team' })
  const nav = page.getByRole('navigation', { name: 'Settings sections' })
  // The app adds Account last (PRD-053 Q1); the prototype has none.
  const tabs = ['Appearance', 'Vault', 'Agents', 'Security', 'Modules', 'Team']
  await expect(nav.getByRole('link')).toHaveText(ui.target === 'app' ? [...tabs, 'Account'] : tabs)
  await expect(nav.getByRole('link', { name: 'Appearance' })).toHaveAttribute('aria-current', 'page')
  const n = (await nav.boundingBox())!
  const content = (await page.getByTestId('settings-content').boundingBox())!
  expect(content.x).toBeGreaterThanOrEqual(n.x + n.width)

  await page.setViewportSize({ width: 375, height: 812 })
  // The app renders the strip again after the pane (its DOM order follows what you see): wait for it.
  await expect(() => expectNearBottom(nav.getByRole('link', { name: 'Appearance' }))).toPass()
  const a = (await nav.getByRole('link', { name: 'Appearance' }).boundingBox())!
  const v = (await nav.getByRole('link', { name: 'Vault' }).boundingBox())!
  expect(Math.abs(a.y - v.y)).toBeLessThan(2)
  expect(v.x).toBeGreaterThan(a.x)
  // Owner, 2026-12-07: the section strip sits at the bottom, under the content.
  await expectNearBottom(nav.getByRole('link', { name: 'Appearance' }))
  expect(a.y).toBeGreaterThan((await page.getByTestId('settings-content').getByRole('heading', { level: 1 }).boundingBox())!.y)
})

test(...item('settings.layout', 'solo: no Team section', { part: 'solo' }), async ({ page, ui }) => {
  await ui.open('/settings/appearance', { mode: 'solo' })
  // The app adds Servers where remote servers can be added (RS5: solo on loopback); the prototype has none.
  // Modules for admins and the solo owner, even with no module (owner decision 2026-12-14).
  const sections = ['Appearance', 'Vault', 'Agents', 'Security', 'Modules']
  await expect(page.getByRole('navigation', { name: 'Settings sections' }).getByRole('link')).toHaveText(ui.target === 'app' ? [...sections, 'Servers', 'Account'] : sections)
})

test(...item('settings.container', 'one content container: same max width and left edge everywhere'), async ({ page, ui }) => {
  await ui.open('/settings/appearance', { mode: 'team' })
  const content = page.getByTestId('settings-content')
  const seen = new Set<string>()
  const measure = async () => {
    const box = (await content.boundingBox())!
    seen.add(`${Math.round(box.x)}|${await content.evaluate(e => getComputedStyle(e).maxWidth)}`)
  }
  for (const s of ['appearance', 'vault', 'agents', 'security']) {
    await ui.go(`/settings/${s}`)
    await expect(content.getByRole('heading', { level: 1 })).toBeVisible()
    await measure()
  }
  const table = (await content.getByRole('table').boundingBox())!
  expect(Math.abs(table.width - (await content.boundingBox())!.width)).toBeLessThan(2)
  await ui.go('/settings/team')
  for (const tab of TEAM_TABS) {
    await page.getByRole('tab', { name: tab }).click()
    await measure()
  }
  expect([...seen]).toEqual([expect.stringMatching(/\|880px$/)])
})

// Not a parity item: a wide table scrolls inside its pane, never the whole page.
test('settings: no sideways page scroll at 768', async ({ page, ui }) => {
  test.skip(test.info().project.name !== 'app-team', 'app target, team instance')
  await page.setViewportSize({ width: 768, height: 1024 })
  await ui.open('/settings/agents', { mode: 'team' })
  for (const path of ['/settings/agents', '/settings/team']) {
    await ui.go(path)
    await expect(page.getByTestId('settings-content').getByRole('table')).toBeVisible()
    expect(await page.evaluate(() => document.documentElement.scrollWidth), path).toBe(768)
  }
})

test(...item('settings.appearance', 'Appearance: Theme, Language, Open notes in, Note width'), async ({ page, ui }) => {
  await ui.open('/settings/appearance')
  const theme = page.getByRole('radiogroup', { name: 'Theme' })
  await expect(theme.getByRole('radio')).toHaveCount(3)
  await expect(theme.getByRole('radio', { name: 'System' })).toBeChecked()
  await expect(page.getByRole('radiogroup', { name: 'Open notes in' }).getByRole('radio', { name: 'Rendered' })).toBeChecked()
  await expect(page.getByRole('radiogroup', { name: 'Note width' }).getByRole('radio', { name: 'Readable' })).toBeChecked()
  await theme.getByRole('radio', { name: 'Dark' }).check()
  await expect.poll(() => ui.cssVar('--fm-canvas')).toBe('#191919')
  if (ui.target === 'app') {
    // Prototype gap: the checklist lists Language, the prototype's Appearance has no such row.
    const lang = page.getByRole('radiogroup', { name: 'Language' })
    await expect(lang.getByRole('radio', { name: 'English' })).toBeChecked()
    await expect(lang.getByRole('radio', { name: 'Français' })).toBeVisible()
  }
})

test(...item('settings.vault', 'Vault: fields, Git snapshots, Snapshot now, owner-only notice, Remove vault'), async ({ page, ui }) => {
  // Owner decision (2026-12-08): admins own every vault on the app (R5a), so the prototype's
  // viewer is split: an admin part (Ada) and a member part (Linus, Archive read).
  await ui.open('/settings/vault', { mode: 'team' })
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(/Vault · Handbook/)
  await expect(page.getByLabel('Name', { exact: true })).toHaveValue('Handbook')
  await expect(page.getByLabel('Folder', { exact: true })).toBeDisabled()
  await expect(page.getByLabel('Folder', { exact: true })).toHaveAccessibleDescription(/never deleted/)
  await expect(page.getByLabel('Content roots')).toBeEditable()
  // Not in the prototype (PRD-049 § 6): the vault's owners set its templates folder.
  if (ui.target === 'app') {
    await expect(page.getByLabel('Templates folder')).toBeEditable()
    // PRD-050 B9a (app only, the prototype has no tabs): General keeps the fields and links to
    // the app-wide Agents page (card A4), Synchronisation holds the Git block, and the tab
    // survives a reload (`?tab=sync`).
    const tabs = page.getByRole('tablist', { name: 'Vault settings' })
    await expect(tabs.getByRole('tab')).toHaveText(['General', 'Synchronisation', 'Modules'])
    await expect(page.getByTestId('settings-content').getByRole('link', { name: 'Agents' })).toHaveAttribute('href', '/settings/agents')
    await expect(page.getByRole('checkbox', { name: /Allow agents on/ })).toHaveCount(0)
    await expect(page.getByRole('radiogroup', { name: 'Git snapshots' })).toHaveCount(0)
    await tabs.getByRole('tab', { name: 'Synchronisation' }).click()
    await expect(page).toHaveURL(/[?&]tab=sync/)
    await page.reload()
    await expect(page.getByRole('tab', { name: 'Synchronisation' })).toHaveAttribute('aria-selected', 'true')
    await expect(page.getByLabel('Name', { exact: true })).toHaveCount(0)
  }
  await expect(page.getByRole('radiogroup', { name: 'Git snapshots' }).getByRole('radio', { name: 'Commit locally' })).toBeChecked()
  await page.getByRole('button', { name: 'Snapshot now' }).click()
  await expect(page.getByRole('status')).toContainText('Snapshot committed')
  await expect(page.getByTestId('settings-content')).toContainText('Snapshot just now')
  if (ui.target === 'app')
    await page.getByRole('tab', { name: 'General' }).click()
  await page.getByRole('button', { name: 'Remove vault…' }).click()
  const dialog = page.getByRole('dialog', { name: /Remove .*Handbook/ })
  await expect(dialog).toContainText('stay on disk')
  await dialog.getByRole('button', { name: 'Cancel' }).click()

  await ui.open('/v/archive/n/index', { mode: 'team', user: 'linus' })
  // Settings open on the vault last shown: let the note page show it first.
  await expect(ui.title()).toBeVisible()
  await ui.go('/settings/vault')
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(/Vault · Archive/)
  await expect(page.getByText('Only a vault owner or an admin can change these settings.')).toBeVisible()
  await expect(page.getByLabel('Name', { exact: true })).toBeDisabled()
  if (ui.target === 'app')
    await expect(page.getByLabel('Templates folder')).toBeDisabled()
  await expect(page.getByRole('button', { name: 'Remove vault…' })).toHaveCount(0)
})

// Revokes and creates tokens: its own instance on the app (the seeded tokens stay for the others).
test(...item('settings.agents', 'Agents: every vault with its switch; MCP endpoint, tokens table, revoke with confirm, create shows the secret once', { mutates: true }), async ({ page, ui }) => {
  await ui.open('/settings/agents')
  // App-wide (card A4): one switch per vault, off but for Handbook (seeded).
  const handbook = page.getByRole('checkbox', { name: 'Allow agents on Handbook' })
  const neomind = page.getByRole('checkbox', { name: 'Allow agents on neomind' })
  await expect(handbook).toBeChecked()
  await expect(neomind).not.toBeChecked()
  await expect(page.getByRole('checkbox', { name: 'Allow agents on Archive' })).not.toBeChecked()
  await expect(page.getByTestId('secret')).toHaveCount(1)
  await expect(page.getByTestId('secret').first().getByRole('button', { name: 'Copy MCP endpoint' })).toBeVisible()
  const table = page.getByRole('table')
  const laptop = table.getByRole('row', { name: /claude-code \(laptop\)/ })
  await expect(laptop).toContainText('write')
  await table.getByRole('row', { name: /ci-docs-check/ }).getByRole('button', { name: 'Revoke' }).click()
  await page.getByRole('dialog', { name: 'Revoke token?' }).getByRole('button', { name: 'Revoke' }).click()
  await expect(table.getByRole('row', { name: /ci-docs-check/ })).toHaveCount(0)

  await page.getByRole('button', { name: 'Create token' }).click()
  const dialog = page.getByRole('dialog', { name: 'Create agent token' })
  await dialog.getByLabel('Name').fill('ci-bot')
  await dialog.getByRole('radiogroup', { name: 'Scope' }).getByRole('radio', { name: 'Read and write' }).check()
  await dialog.getByRole('button', { name: 'Create' }).click()
  await expect(dialog.getByTestId('secret')).toContainText('fm_agent_')
  await expect(dialog.getByRole('button', { name: 'Copy token' })).toBeVisible()
  await dialog.getByRole('button', { name: 'Close' }).click()
  await expect(table.getByRole('row', { name: /ci-bot/ })).toContainText('write')

  // A switch round-trips: on shows the vault's endpoint and (empty) tokens, off hides them.
  await neomind.click()
  await expect(neomind).toBeChecked()
  const tokens = page.getByRole('region', { name: 'neomind' })
  await expect(tokens.getByRole('heading', { name: 'Tokens · neomind' })).toBeVisible()
  await expect(tokens.getByRole('table')).toContainText('No tokens yet.')
  await neomind.click()
  await expect(neomind).not.toBeChecked()
  await expect(tokens.getByRole('table')).toHaveCount(0)
  if (ui.target === 'app') {
    await page.reload()
    await expect(page.getByRole('checkbox', { name: 'Allow agents on neomind' })).not.toBeChecked()
  }
})

// Two shapes (README.md § Targets): the app sets no lock from a cancelled dialog, so "Lock now"
// runs on a PIN-locked instance (UI-9), as palette.commands' `pin` part.
test(...item('settings.security-solo', 'Security (solo, no lock): lock mode, loopback note, Change…', { part: 'none' }), async ({ page, ui }) => {
  await ui.open('/settings/security', { mode: 'solo' })
  const lock = page.getByRole('radiogroup', { name: 'Lock' })
  await expect(lock.getByRole('radio', { name: 'No lock' })).toBeChecked()
  await expect(lock.getByRole('radio', { name: 'Master password' })).toBeVisible()
  await expect(page.getByTestId('settings-content')).toContainText('loopback')
  await lock.getByRole('radio', { name: 'PIN' }).check()
  await page.getByRole('button', { name: 'Change…' }).click()
  const dialog = page.getByRole('dialog', { name: 'Set a PIN' })
  await expect(dialog.getByLabel('New PIN (6+ digits)')).toBeVisible()
  await expect(dialog.getByLabel('Repeat PIN')).toBeVisible()
  await dialog.getByRole('button', { name: 'Cancel' }).click()
})

test(...item('settings.security-solo', 'Security (solo, PIN lock): Lock now', { part: 'pin' }), async ({ page, ui }) => {
  await ui.open('/settings/security', { mode: 'solo', lock: 'pin' })
  await page.keyboard.type('123456')
  // The lock card has an h1 too: wait for the settings behind it.
  await expect(page.getByRole('radiogroup', { name: 'Lock' }).getByRole('radio', { name: 'PIN' })).toBeChecked({ timeout: UNLOCK_TIMEOUT })
  await page.getByRole('button', { name: 'Lock now' }).click()
  await expect(page.getByRole('heading', { name: 'Unlock FluffMind' })).toBeVisible()
})

test(...item('settings.security-team', 'Security (team): sessions, Sign out, Sign out everywhere, Change password…'), async ({ page, ui }) => {
  await ui.open('/settings/security', { mode: 'team' })
  await expect(page.getByRole('heading', { name: 'Your sessions' })).toBeVisible()
  await expect(page.getByRole('row', { name: /This browser/ })).toContainText('current')
  await expect(page.getByRole('row', { name: /Firefox on Linux/ }).getByRole('button', { name: 'Sign out' })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Sign out everywhere' })).toBeVisible()
  await page.getByRole('button', { name: 'Change password…' }).click()
  const dialog = page.getByRole('dialog', { name: 'Set a password' })
  await expect(dialog.getByLabel('New password')).toBeVisible()
  await expect(dialog.getByLabel('Repeat password')).toBeVisible()
})

test(...item('settings.team-members', 'Team → Members: filter, invite, disabled badge, teams, role, ⋯ menu'), async ({ page, ui }) => {
  await ui.open('/settings/team', { mode: 'team' })
  const tabs = page.getByRole('tablist', { name: 'Team' })
  await expect(tabs.getByRole('tab')).toHaveText(TEAM_TABS)
  await expect(tabs.getByRole('tab', { name: 'Members' })).toHaveAttribute('aria-selected', 'true')
  await expect(page.getByRole('button', { name: 'Invite people' })).toBeVisible()
  await expect(page.getByRole('row', { name: /Bob/ })).toContainText('disabled')
  await expect(page.getByRole('row', { name: /Linus T\./ })).toContainText(/core\s*ops/)
  await expect(page.getByRole('combobox', { name: 'Role of Ada Lovelace' })).toHaveValue('Admin')
  await page.getByRole('button', { name: 'More actions for Linus T.' }).click()
  const menu = page.getByRole('menu', { name: 'User actions' })
  await expect(menu.getByRole('menuitem')).toHaveText([/Reset password link/, /Sign out everywhere/, /Disable user/])
  await page.keyboard.press('Escape')
  const filter = page.getByRole('textbox', { name: 'Filter people' })
  await filter.fill('grace')
  await expect(filter).toHaveValue('grace')
  if (ui.target === 'app') {
    // Prototype gap: its filter field does not filter.
    await expect(page.getByRole('row', { name: /@example\.org/ })).toHaveCount(1)
  }
})

test(...item('settings.team-teams', 'Team → Teams: members and vaults, New team'), async ({ page, ui }) => {
  await ui.open('/settings/team', { mode: 'team' })
  await page.getByRole('tab', { name: 'Teams' }).click()
  await expect(page.getByRole('tab', { name: 'Teams' })).toHaveAttribute('aria-selected', 'true')
  await expect(page.getByRole('row', { name: /^core/ })).toContainText(/2\s*Handbook, Archive/)
  await expect(page.getByRole('row', { name: /^ops/ })).toContainText('2')
  await expect(page.getByRole('button', { name: 'New team' })).toBeVisible()
})

test(...item('settings.team-access', 'Team → Vault access: vault select, grants, access select, remove, add, legend'), async ({ page, ui }) => {
  await ui.open('/settings/team', { mode: 'team' })
  await page.getByRole('tab', { name: 'Vault access' }).click()
  await expect(page.getByRole('combobox', { name: 'Vault' })).toHaveValue('handbook')
  await expect(page.getByRole('row', { name: /core/ })).toContainText('team')
  await expect(page.getByRole('combobox', { name: 'Access for core' })).toHaveValue('write')
  await expect(page.getByRole('combobox', { name: 'Access for Linus T.' })).toHaveValue('owner')
  await expect(page.getByRole('button', { name: 'Remove' })).toHaveCount(2)
  await expect(page.getByRole('button', { name: 'Add team or person' })).toBeVisible()
  await expect(page.getByTestId('settings-content')).toContainText('read: browse')
  await page.getByRole('combobox', { name: 'Vault' }).selectOption('archive')
  await expect(page.getByRole('combobox', { name: 'Access for core' })).toHaveValue('read')
})

test(...item('settings.team-invites', 'Team → Invitations: pending links, Copy link, Revoke'), async ({ page, ui }) => {
  await ui.open('/settings/team', { mode: 'team' })
  await page.getByRole('tab', { name: 'Invitations' }).click()
  const row = page.getByRole('row', { name: /team core/ })
  await expect(row).toContainText('Handbook write')
  await expect(row).toContainText('in 6 d')
  await expect(row).toContainText('0 / 1')
  await expect(row.getByRole('button', { name: 'Revoke' })).toBeVisible()
  if (ui.target === 'prototype') {
    // Prototype gap (owner decision 2026-12-08): the binary keeps invitation links hashed, so
    // the app copies a link only when it is created (settings.invite-dialog), never from here.
    await row.getByRole('button', { name: 'Copy link' }).click()
    await expect(page.getByRole('status')).toContainText('Copied: https://')
  }
  else {
    await expect(row.getByRole('button', { name: 'Copy link' })).toHaveCount(0)
  }
})

test(...item('settings.invite-dialog', 'invite dialog: team, vault + access, expiry, single use, link with copy'), async ({ page, ui }) => {
  await ui.open('/settings/team', { mode: 'team' })
  await page.getByRole('button', { name: 'Invite people' }).click()
  const dialog = page.getByRole('dialog', { name: 'Invite people' })
  await expect(dialog.getByRole('combobox', { name: 'Add to team' })).toBeVisible()
  await expect(dialog.getByRole('combobox', { name: 'Give access to a vault' })).toBeVisible()
  await expect(dialog.getByRole('combobox', { name: 'Access level' })).toHaveValue('write')
  await expect(dialog.getByRole('combobox', { name: 'Link expires' })).toBeVisible()
  await expect(dialog.getByRole('checkbox', { name: 'Single use' })).toBeChecked()
  await dialog.getByRole('button', { name: 'Create link' }).click()
  await expect(dialog).toContainText('No email is sent')
  await dialog.getByRole('button', { name: 'Copy invitation link' }).click()
  // The app's link is on its own origin (http on the test instance).
  await expect(page.getByRole('status')).toContainText(/Copied: https?:\/\/\S+\/invite\//)
})

test(...item('settings.mobile', 'mobile: Team tabs at the bottom; Invite people and Create token under their table'), async ({ page, ui }) => {
  await page.setViewportSize({ width: 375, height: 812 })
  await ui.open('/settings/team', { mode: 'team' })
  // Owner, 2026-12-07: section controls at the bottom, near the thumbs.
  const tabs = page.getByRole('tablist', { name: 'Team' })
  const strip = (await page.getByRole('navigation', { name: 'Settings sections' }).boundingBox())!
  for (const tab of TEAM_TABS) {
    await tabs.getByRole('tab', { name: tab }).click()
    await expectNearBottom(tabs.getByRole('tab', { name: tab }))
    const t = (await tabs.boundingBox())!
    expect(t.y + t.height).toBeLessThanOrEqual(strip.y + 1)
  }
  const under = async (button: string) => {
    const b = (await page.getByRole('button', { name: button }).boundingBox())!
    const table = (await page.getByRole('table').boundingBox())!
    expect(b.y).toBeGreaterThanOrEqual(table.y + table.height - 1)
  }
  await tabs.getByRole('tab', { name: 'Members' }).click()
  await under('Invite people')
  await ui.go('/settings/agents')
  await expect(page.getByRole('table')).toBeVisible()
  await under('Create token')
})
