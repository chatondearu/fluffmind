// useToast: info toasts auto-dismiss, errors stay until closed, copy never claims a failed copy.
import assert from 'node:assert/strict'
import { mock, test } from 'node:test'
import { ACTION_TOAST_DURATION_MS, TOAST_DURATION_MS, useToast } from './toast.ts'

test('info toasts leave after the duration, errors stay', () => {
  mock.timers.enable({ apis: ['setTimeout'] })
  const { toasts, show, dismiss } = useToast()
  show('Copied: x')
  const errorId = show('Snapshot failed', 'error')
  assert.deepEqual(toasts.value.map(t => t.tone), ['info', 'error'])
  mock.timers.tick(TOAST_DURATION_MS)
  assert.deepEqual(toasts.value.map(t => t.message), ['Snapshot failed'])
  dismiss(errorId)
  assert.equal(toasts.value.length, 0)
  mock.timers.reset()
})

test('an action runs once and closes its toast', () => {
  const { toasts, show, act } = useToast()
  let runs = 0
  const id = show('Template inserted', 'info', { label: 'Undo', run: () => runs++ })
  act(id)
  act(id)
  assert.equal(runs, 1)
  assert.equal(toasts.value.length, 0)
})

test('an action toast lasts 10 s and its time stops while paused', () => {
  mock.timers.enable({ apis: ['setTimeout', 'Date'] })
  const { toasts, show, pause, resume } = useToast()
  const id = show('Template inserted', 'info', { label: 'Undo', run: () => {} })
  mock.timers.tick(TOAST_DURATION_MS)
  assert.equal(toasts.value.length, 1)
  pause(id)
  mock.timers.tick(ACTION_TOAST_DURATION_MS)
  assert.equal(toasts.value.length, 1)
  resume(id)
  mock.timers.tick(ACTION_TOAST_DURATION_MS - TOAST_DURATION_MS - 1)
  assert.equal(toasts.value.length, 1)
  mock.timers.tick(1)
  assert.equal(toasts.value.length, 0)
  mock.timers.reset()
})

test('copy toasts the failure as an error when the clipboard refuses', async () => {
  const { toasts, copy, dismiss } = useToast()
  const clipboard = { writeText: async () => { throw new Error('denied') } }
  Object.defineProperty(globalThis, 'navigator', { value: { clipboard }, configurable: true })
  assert.equal(await copy('secret', 'Copied: secret', 'Could not copy'), false)
  assert.deepEqual(toasts.value.map(t => [t.message, t.tone]), [['Could not copy', 'error']])
  dismiss(toasts.value[0].id)

  clipboard.writeText = async () => {}
  assert.equal(await copy('secret', 'Copied: secret', 'Could not copy'), true)
  assert.deepEqual(toasts.value.map(t => [t.message, t.tone]), [['Copied: secret', 'info']])
})
