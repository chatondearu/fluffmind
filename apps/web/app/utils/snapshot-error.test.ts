import { describe, expect, it } from 'vitest'
import { snapshotRefusal } from './snapshot-error'

describe('snapshotRefusal', () => {
  it('reads a 429 as a wait', () => {
    expect(snapshotRefusal({ statusCode: 429, data: { retryAfter: 7 } })).toEqual({ kind: 'wait', seconds: 7 })
    expect(snapshotRefusal({ status: 429 })).toEqual({ kind: 'wait', seconds: 10 })
  })
  it('reads anything else as a failure', () => {
    expect(snapshotRefusal({ statusCode: 500 })).toEqual({ kind: 'failed' })
    expect(snapshotRefusal(null)).toEqual({ kind: 'failed' })
  })
})
