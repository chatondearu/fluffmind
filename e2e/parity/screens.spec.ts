// Screenshot parity: each key screen at 375 / 768 / 1440 against the prototype baselines in
// __screenshots__/. The app comparison is reported only until the screen's card is done.
import type { Locator, Page } from '@playwright/test'
import { expect, type OpenOptions, screens, test } from './parity'

const NOTE = '/v/handbook/n/guides/onboarding'
const h1 = (p: Page) => p.getByRole('heading', { level: 1 }).first()

const SCREENS: Record<string, { path: string, opts?: OpenOptions, ready: (p: Page) => Locator | Promise<Locator> }> = {
  'note': { path: NOTE, ready: h1 },
  'missing': { path: '/v/handbook/n/nope', ready: p => p.getByRole('heading', { name: 'This note does not exist' }) },
  'tag': { path: '/v/handbook/tag/process', ready: h1 },
  'palette': { path: NOTE, ready: async (p) => {
    await expect(h1(p)).toBeVisible()
    await p.keyboard.press('ControlOrMeta+k')
    return p.getByRole('dialog', { name: 'Command palette' })
  } },
  'graph': { path: '/v/handbook/graph', ready: p => p.getByRole('img', { name: /^Graph of/ }) },
  'board': { path: '/v/handbook/n/sprint-board', ready: h1 },
  'lock': { path: NOTE, opts: { mode: 'solo', lock: 'pin' }, ready: h1 },
  'onboarding': { path: '/onboarding', opts: { mode: 'solo' }, ready: h1 },
  'settings-agents': { path: '/settings/agents', ready: h1 },
  'settings-team': { path: '/settings/team', opts: { mode: 'team' }, ready: h1 },
}
const SIZES = [[375, 812], [768, 1024], [1440, 900]] as const

for (const name of Object.keys(SCREENS)) {
  if (!screens[name])
    throw new Error(`screen ${name}: missing from e2e/parity/status.json`)
}

for (const [name, entry] of Object.entries(screens)) {
  const screen = SCREENS[name]
  if (!screen)
    throw new Error(`screen ${name}: in status.json but not defined in screens.spec.ts`)
  for (const [width, height] of SIZES) {
    test(`screen ${name} @ ${width}`, { tag: ['@screen', `@${entry.card}`], annotation: { type: 'parity-screen', description: name } }, async ({ page, ui }, info) => {
      // Local convenience only: CI (Linux) never skips, so a done screen always runs there.
      test.skip(!process.env.CI && process.platform !== 'linux' && !process.env.PARITY_SCREENSHOTS, 'baselines are rendered on Linux (CI); set PARITY_SCREENSHOTS=1 to run anyway')
      await page.setViewportSize({ width, height })
      await ui.open(screen.path, screen.opts)
      const file = `${name}-${width}.png`
      if (ui.target === 'prototype' || entry.done) {
        await expect(await screen.ready(page)).toBeVisible()
        await expect(page).toHaveScreenshot(file)
        return
      }
      try {
        // A screen the app does not have yet (its card not done) is reported like a diff.
        await expect(await screen.ready(page)).toBeVisible({ timeout: 5000 })
        await expect(page).toHaveScreenshot(file)
      }
      catch {
        // Reported, not failing: the diff images are attached to the report.
        info.annotations.push({ type: 'parity-diff', description: `${name} @ ${width} differs from the prototype (required once ${entry.card} is done)` })
      }
    })
  }
}
