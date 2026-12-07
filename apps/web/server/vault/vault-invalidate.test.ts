import { afterEach, describe, expect, it } from 'vitest'
import {
  clearVaultInvalidateSubscribers,
  publishVaultInvalidate,
  subscribeVaultInvalidate,
} from './vault-invalidate'

describe('vault invalidate hub', () => {
  afterEach(() => {
    clearVaultInvalidateSubscribers()
  })

  it('delivers an event to a second subscriber after publish', () => {
    const first: unknown[] = []
    const second: unknown[] = []
    subscribeVaultInvalidate('ws-a', e => first.push(e))
    subscribeVaultInvalidate('ws-a', e => second.push(e))
    subscribeVaultInvalidate('ws-b', () => {
      throw new Error('wrong workspace')
    })

    const event = publishVaultInvalidate('ws-a', {
      reason: 'note-write',
      noteId: 'writers/user/alice/hello',
    })

    expect(event.type).toBe('vault-invalidate')
    expect(first).toHaveLength(1)
    expect(second).toHaveLength(1)
    expect(first[0]).toMatchObject({
      workspaceId: 'ws-a',
      reason: 'note-write',
      noteId: 'writers/user/alice/hello',
    })
    expect(second[0]).toEqual(first[0])
  })

  it('stops delivering after unsubscribe (a closed event stream)', () => {
    const seen: unknown[] = []
    const unsubscribe = subscribeVaultInvalidate('ws-a', e => seen.push(e))
    unsubscribe()
    publishVaultInvalidate('ws-a', { reason: 'note-publish', noteId: 'hello' })
    expect(seen).toHaveLength(0)
  })
})
