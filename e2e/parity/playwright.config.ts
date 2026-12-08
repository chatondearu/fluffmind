// UI parity suite (foam/board/ui-redesign-0-parity-suite.md): the same tests run against
// the validated prototype and, once R4a's SPA exists, against the app.
import path from 'node:path'
import { pathToFileURL } from 'node:url'
import { defineConfig, devices } from '@playwright/test'

// One `app*` project per running instance; its metadata is the instance's shape (README.md § Targets).
// With PARITY_APP_BIN, global-setup.ts starts both on these ports and stops them after the run.
const bin = process.env.PARITY_APP_BIN
const instances = [
  { name: 'app', url: process.env.PARITY_APP_URL ?? (bin && 'http://127.0.0.1:8788'), mode: process.env.PARITY_APP_MODE ?? 'solo', lock: process.env.PARITY_APP_LOCK ?? 'none' },
  { name: 'app-team', url: process.env.PARITY_APP_TEAM_URL ?? (bin && 'http://127.0.0.1:8789'), mode: 'team', lock: 'users' },
]
const report = path.join(__dirname, '../../playwright-report')

export default defineConfig({
  testDir: '.',
  globalSetup: path.join(__dirname, 'global-setup.ts'),
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  workers: process.env.CI ? 4 : undefined,
  reporter: process.env.CI
    ? [['list'], ['html', { open: 'never', outputFolder: report }], ['json', { outputFile: path.join(report, 'results.json') }]]
    : 'list',
  outputDir: path.join(__dirname, '../../test-results/parity'),
  // One baseline per screen and width, shared by both targets: the prototype is the reference.
  snapshotPathTemplate: '{testDir}/__screenshots__/{arg}{ext}',
  expect: {
    toHaveScreenshot: {
      animations: 'disabled',
      caret: 'hide',
      threshold: 0.2,
      maxDiffPixelRatio: 0.01,
      stylePath: path.join(__dirname, 'screenshot.css'),
    },
  },
  use: {
    ...devices['Desktop Chrome'],
    viewport: { width: 1440, height: 900 },
    locale: 'en-US',
    timezoneId: 'UTC',
    trace: 'retain-on-failure',
  },
  projects: [
    { name: 'prototype', use: { baseURL: pathToFileURL(path.resolve(__dirname, '../../prototypes/ui-redesign/index.html')).href } },
    // The app target exists only when a running SPA is given (R4a); see README.md.
    ...instances.filter(i => i.url).map(i => ({ name: i.name, use: { baseURL: i.url }, metadata: { mode: i.mode, lock: i.lock } })),
  ],
})
