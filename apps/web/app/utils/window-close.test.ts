import { describe, expect, it, vi } from 'vitest'

import { answerClose, type CloseParticipant, closeHook, closeQuestion } from './window-close'

async function settle(hook: ReturnType<typeof closeHook>) {
  await vi.waitFor(() => expect(['close', 'stay']).toContain(hook.state()))
  return hook.state()
}

describe('closeHook', () => {
  it('saves every open editor before it answers close', async () => {
    let saved = 0
    const later = () => new Promise<void>(resolve => setTimeout(() => { saved++; resolve() }, 10))
    const ask = vi.fn(async () => true)
    const hook = closeHook(new Set<CloseParticipant>([{ flush: later, unsaved: () => false }, { flush: later }]), ask)
    expect(hook.start()).toBe('saving')
    expect(await settle(hook)).toBe('close')
    expect(saved).toBe(2)
    expect(ask).not.toHaveBeenCalled()
  })

  it('a save that failed (or a file that cannot be saved) keeps the window open unless the user confirms', async () => {
    const order: string[] = []
    let answer = false
    const failed: CloseParticipant = {
      flush: async () => { order.push('save') },
      unsaved: () => true,
    }
    const hook = closeHook(new Set([failed]), async () => {
      order.push('ask')
      return answer
    })
    hook.start()
    expect(await settle(hook)).toBe('stay')
    expect(order).toEqual(['save', 'ask'])

    // A second close asks again; "Close anyway" closes.
    answer = true
    hook.start()
    expect(await settle(hook)).toBe('close')
  })

  it('a close in progress is not restarted, and a bug in a save stays rather than losing edits', async () => {
    const flush = vi.fn(() => Promise.reject(new Error('offline')))
    const hook = closeHook(new Set<CloseParticipant>([{ flush, unsaved: () => true }]), async () => false)
    hook.start()
    hook.start()
    expect(await settle(hook)).toBe('stay')
    expect(flush).toHaveBeenCalledTimes(1)
  })

  it('the app dialog answers through answerClose; one closed unanswered means stay', async () => {
    const hook = closeHook(new Set<CloseParticipant>([{ unsaved: () => true }]))
    hook.start()
    await vi.waitFor(() => expect(closeQuestion.value).toBe(true))
    expect(hook.state()).toBe('asking')
    answerClose(false)
    expect(await settle(hook)).toBe('stay')
    expect(closeQuestion.value).toBe(false)
  })
})
