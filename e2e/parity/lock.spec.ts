// Epic § Lock, sign-in, onboarding (UI-8).
import { expect, item, paste, test } from './parity'

const NOTE = '/v/handbook/n/guides/onboarding'

test(...item('lock.pin', 'lock card: PIN as 6 fields, auto-advance, Backspace back, paste fills and submits'), async ({ page, ui }) => {
  await ui.open(NOTE, { mode: 'solo', lock: 'pin' })
  await expect(page.getByRole('heading', { name: 'Unlock FluffMind' })).toBeVisible()
  await expect(page.getByRole('main')).toContainText('on this computer')
  const digits = page.getByLabel(/^PIN digit \d of 6$/)
  await expect(digits).toHaveCount(6)
  await expect(digits.first()).toBeFocused()
  await page.keyboard.type('1')
  await expect(digits.nth(1)).toBeFocused()
  await page.keyboard.press('Backspace')
  await expect(digits.first()).toBeFocused()
  await expect(digits.first()).toHaveValue('')
  await paste(digits.first(), '123456')
  await expect(ui.sidebar()).toBeVisible()
  await expect(ui.title()).toHaveText('Onboarding')
})

test(...item('lock.password', 'password lock: field + Show/Hide (aria-pressed)'), async ({ page, ui }) => {
  await ui.open(NOTE, { mode: 'solo', lock: 'password' })
  const field = page.getByLabel('Master password')
  await expect(field).toHaveAttribute('type', 'password')
  const show = page.getByRole('button', { name: 'Show' })
  await expect(show).toHaveAttribute('aria-pressed', 'false')
  await show.click()
  await expect(field).toHaveAttribute('type', 'text')
  await expect(page.getByRole('button', { name: 'Hide' })).toHaveAttribute('aria-pressed', 'true')
  await field.fill('fluffmind')
  await field.press('Enter')
  await expect(ui.title()).toHaveText('Onboarding')
})

// The binary's limits (R4b): 5 tries, a 30 s lockout, then each further failure doubles it.
// On the app the server counts the lockout, so the test waits it out for real; `mutates`
// gives it a PIN instance of its own (a lockout would stop every other test of the run).
test(...item('lock.lockout', 'wrong attempts left, then a live countdown with fields disabled, doubling', { mutates: true }), async ({ page, ui }) => {
  test.setTimeout(120_000)
  await page.clock.install()
  await ui.open(NOTE, { mode: 'solo', lock: 'pin' })
  const digits = page.getByLabel(/^PIN digit \d of 6$/)
  const wrong = async () => {
    await expect(digits.first()).toBeFocused()
    await page.keyboard.type('000000')
  }
  for (let left = 4; left >= 1; left--) {
    await wrong()
    await expect(page.getByText(`Wrong PIN. ${left} attempt${left === 1 ? '' : 's'} left.`)).toBeVisible()
  }
  await wrong()
  await expect(page.getByText('Too many attempts. Try again in 30 s.')).toBeVisible()
  await expect(digits.first()).toBeDisabled()
  await page.clock.fastForward(1000)
  await expect(page.getByText('Too many attempts. Try again in 29 s.')).toBeVisible()
  if (ui.target === 'app')
    await new Promise(resolve => setTimeout(resolve, 30_000))
  await page.clock.fastForward(30000)
  await expect(digits.first()).toBeEnabled()
  await wrong()
  await expect(page.getByText('Too many attempts. Try again in 60 s.')).toBeVisible()
})

test(...item('lock.team-signin', 'team sign-in: email + password, invitation hint'), async ({ page, ui }) => {
  await ui.open(NOTE, { mode: 'team', lock: 'users' })
  await expect(page.getByRole('heading', { name: 'Sign in to FluffMind' })).toBeVisible()
  await expect(page.getByLabel('Email')).toBeVisible()
  await expect(page.getByLabel('Password')).toHaveAttribute('type', 'password')
  await expect(page.getByRole('button', { name: 'Sign in' })).toBeVisible()
  await expect(page.getByText('No account? Ask an admin for an invitation link.')).toBeVisible()
})

test(...item('lock.onboarding', 'onboarding: source cards, name error, folder help, snapshots, opens the new vault', { mutates: true }), async ({ page, ui }) => {
  await ui.open('/onboarding', { mode: 'solo' })
  await expect(page.getByRole('heading', { name: 'Welcome to FluffMind' })).toBeVisible()
  await expect(page.getByText(/Step 1 of 2/)).toBeVisible()
  await expect(page.getByRole('radio', { name: /^Existing folder/ })).toBeChecked()
  await expect(page.getByRole('radio', { name: /^New empty folder/ })).toBeVisible()
  await expect(page.getByRole('radio', { name: /^Git remote/ })).toBeVisible()
  await expect(page.getByLabel('Folder path')).toHaveAccessibleDescription('A folder on this computer.')
  await expect(page.getByText(/Step 2 of 2/)).toBeVisible()
  await expect(page.getByRole('radiogroup', { name: 'Snapshots' }).getByRole('radio', { name: 'Commit locally' })).toBeChecked()
  await expect(page.getByRole('main')).toContainText('snapshots show “unavailable”')
  await expect(page.getByRole('button', { name: 'Back' })).toBeVisible()
  await page.getByRole('button', { name: 'Open vault' }).click()
  await expect(page.getByText('Give the vault a name.')).toBeVisible()
  await page.getByLabel('Name', { exact: true }).fill('Research')
  await page.getByRole('button', { name: 'Open vault' }).click()
  await expect(ui.title()).toHaveText('Research')
  await expect(page).toHaveURL(/\/v\/research\/n\/index$/)
})
