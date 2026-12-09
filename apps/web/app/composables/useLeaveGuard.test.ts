import { describe, expect, it, vi } from 'vitest'
import { nextTick, ref } from 'vue'

import { leaveRightPane, useLeaveGuard } from './useLeaveGuard'

describe('useLeaveGuard', () => {
  it('leaves at once when nothing is unsaved, or once a pending save made it so', async () => {
    const dirty = ref(false)
    const flush = vi.fn(async () => {
      dirty.value = false
    })
    const guard = useLeaveGuard({ unsaved: () => dirty.value, flush, routes: false })
    expect(await guard.confirmLeave()).toBe(true)
    expect(flush).not.toHaveBeenCalled()

    dirty.value = true
    expect(await guard.confirmLeave()).toBe(true)
    expect(flush).toHaveBeenCalledOnce()
    expect(guard.leaving.value).toBe(false)
  })

  it('asks when the save fails (a 409): Stay keeps the page, Leave goes', async () => {
    const failed = ref(true)
    const guard = useLeaveGuard({ unsaved: () => failed.value, flush: async () => {}, routes: false })

    const stay = guard.confirmLeave()
    await vi.waitFor(() => expect(guard.leaving.value).toBe(true))
    await nextTick() // the dialog is open
    guard.leaving.value = false // then closed without confirming
    expect(await stay).toBe(false)

    const leave = guard.confirmLeave()
    await vi.waitFor(() => expect(guard.leaving.value).toBe(true))
    guard.settle(true)
    expect(await leave).toBe(true)
  })

  it('the right pane asks before the split replaces or closes it (an edit refused offline)', async () => {
    const offline = ref(true)
    const guard = useLeaveGuard({ unsaved: () => offline.value, flush: async () => {}, routes: false })
    const stay = leaveRightPane()
    await vi.waitFor(() => expect(guard.leaving.value).toBe(true))
    guard.settle(false)
    expect(await stay).toBe(false)

    offline.value = false
    expect(await leaveRightPane()).toBe(true)
  })

  it('stops waiting for a hung save after its time limit, then asks', async () => {
    const guard = useLeaveGuard({ unsaved: () => true, flush: () => new Promise(() => {}), routes: false, flushTimeoutMs: 10 })
    const answer = guard.confirmLeave()
    await vi.waitFor(() => expect(guard.leaving.value).toBe(true))
    guard.settle(false)
    expect(await answer).toBe(false)
  })
})
