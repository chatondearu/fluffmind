import { describe, expect, it, vi } from 'vitest'

import { type CloseParticipant, closeHook } from './window-close'

async function settle(hook: ReturnType<typeof closeHook>) {
  await vi.waitFor(() => expect(['close', 'stay']).toContain(hook.state()))
  return hook.state()
}

describe('closeHook', () => {
  it('saves every open editor before it answers close', async () => {
    let saved = 0
    const later = () => new Promise<void>(resolve => setTimeout(() => { saved++; resolve() }, 10))
    const hook = closeHook(new Set<CloseParticipant>([{ flush: later }, { flush: later }]))
    expect(hook.start()).toBe('saving')
    expect(await settle(hook)).toBe('close')
    expect(saved).toBe(2)
  })

  it('asks an editor that cannot save, after the saves, and stays when told to', async () => {
    const order: string[] = []
    const keep: CloseParticipant = { confirm: () => { order.push('ask'); return Promise.resolve(false) } }
    const save = { flush: async () => { order.push('save') } }
    const hook = closeHook(new Set<CloseParticipant>([keep, save]))
    hook.start()
    expect(await settle(hook)).toBe('stay')
    expect(order).toEqual(['save', 'ask'])

    // A second close asks again; leaving closes.
    keep.confirm = () => true
    hook.start()
    expect(await settle(hook)).toBe('close')
  })

  it('a failed save still closes (its error stays on the page) and a close in progress is not restarted', async () => {
    const flush = vi.fn(() => Promise.reject(new Error('offline')))
    const hook = closeHook(new Set<CloseParticipant>([{ flush }]))
    hook.start()
    hook.start()
    expect(await settle(hook)).toBe('close')
    expect(flush).toHaveBeenCalledTimes(1)
  })
})
