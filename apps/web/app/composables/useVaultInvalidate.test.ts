import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

// Nuxt auto-import, stubbed before the module loads.
vi.stubGlobal('vaultApi', (vault: string, path: string) => `/api/${path}?vault=${vault}`)

/** An `EventSource` the test drives: `fail` is an HTTP error, `drop` a dropped 200 stream. */
class FakeSource extends EventTarget {
  static CONNECTING = 0
  static OPEN = 1
  static CLOSED = 2
  static opened: FakeSource[] = []
  readyState = FakeSource.CONNECTING
  closed = false

  constructor(public url: string) {
    super()
    FakeSource.opened.push(this)
  }

  open() {
    this.readyState = FakeSource.OPEN
    this.dispatchEvent(new Event('open'))
  }

  send(data: unknown) {
    this.dispatchEvent(new MessageEvent('message', { data: JSON.stringify(data) }))
  }

  fail() {
    this.readyState = FakeSource.CLOSED
    this.dispatchEvent(new Event('error'))
  }

  drop() {
    this.readyState = FakeSource.CONNECTING
    this.dispatchEvent(new Event('error'))
  }

  close() {
    this.readyState = FakeSource.CLOSED
    this.closed = true
  }
}
vi.stubGlobal('EventSource', FakeSource)

const { reopened, vaultEvents } = await import('./useVaultInvalidate')

const last = () => FakeSource.opened.at(-1)!

beforeEach(() => {
  vi.useFakeTimers()
  FakeSource.opened = []
})
afterEach(() => vi.useRealTimers())

/** The waits between the sources opened while each new one fails at once. */
function delaysOfFailures(count: number): number[] {
  const delays: number[] = []
  for (let i = 0; i < count; i++) {
    const before = FakeSource.opened.length
    last().fail()
    let waited = 0
    while (FakeSource.opened.length === before) {
      vi.advanceTimersByTime(100)
      waited += 100
    }
    delays.push(waited)
  }
  return delays
}

describe('vaultEvents', () => {
  it('opens the vault\'s stream and passes its events on', () => {
    const seen = vi.fn()
    vaultEvents(() => 'dedibox~notes', seen).connect()
    expect(last().url).toBe('/api/events?vault=dedibox~notes')
    last().open()
    last().send({ type: 'vault-invalidate', workspaceId: 'dedibox~notes', reason: 'note-write', noteId: 'a' })
    expect(seen).toHaveBeenCalledExactlyOnceWith({ type: 'vault-invalidate', workspaceId: 'dedibox~notes', reason: 'note-write', noteId: 'a' })
  })

  it('reconnects a closed source with growing delays up to 30 s', () => {
    vaultEvents(() => 'notes', vi.fn()).connect()
    expect(delaysOfFailures(7)).toEqual([1000, 2000, 4000, 8000, 16000, 30000, 30000])
    expect(FakeSource.opened.slice(0, -1).every(s => s.closed)).toBe(true)
  })

  it('leaves a dropped stream to the browser\'s own retry', () => {
    vaultEvents(() => 'notes', vi.fn()).connect()
    last().open()
    last().drop()
    vi.advanceTimersByTime(60_000)
    expect(FakeSource.opened).toHaveLength(1)
  })

  it('starts again from 1 s once a stream opens, or after a message', () => {
    vaultEvents(() => 'notes', vi.fn()).connect()
    expect(delaysOfFailures(3)).toEqual([1000, 2000, 4000])
    last().open()
    expect(delaysOfFailures(2)).toEqual([1000, 2000])
    last().send({ type: 'vault-invalidate', workspaceId: 'notes', reason: 'index' })
    expect(delaysOfFailures(2)).toEqual([1000, 2000])
  })

  it('asks for one full refresh once a stream opens again after an error', () => {
    const seen = vi.fn()
    vaultEvents(() => 'fake~notes', seen).connect()
    last().open()
    expect(seen).not.toHaveBeenCalled()
    // The remote went down: two failed attempts, then it is back.
    delaysOfFailures(2)
    expect(seen).not.toHaveBeenCalled()
    expect(reopened['fake~notes']).toBeUndefined()
    last().open()
    expect(seen).toHaveBeenCalledExactlyOnceWith({ type: 'vault-invalidate', workspaceId: 'fake~notes', reason: 'index' })
    // An editor holding a refused save hears it too (useRemoteRetry).
    expect(reopened['fake~notes']).toBe(1)
    // The next remote save refreshes as before.
    last().send({ type: 'vault-invalidate', workspaceId: 'fake~notes', reason: 'note-write', noteId: 'b' })
    expect(seen).toHaveBeenCalledTimes(2)
    // The browser's own retry of a dropped stream asks for it too, 10 s after the last one at
    // the soonest.
    last().drop()
    last().open()
    expect(seen).toHaveBeenCalledTimes(2)
    vi.advanceTimersByTime(10_000)
    expect(seen).toHaveBeenCalledTimes(3)
    expect(seen).toHaveBeenLastCalledWith({ type: 'vault-invalidate', workspaceId: 'fake~notes', reason: 'index' })
  })

  it('refreshes once per 10 s however often a stream reopens, the last one never dropped', () => {
    const seen = vi.fn()
    vaultEvents(() => 'fake~notes', seen).connect()
    last().open()
    // A remote that opens then ends its stream every second for 25 s.
    for (let i = 0; i < 25; i++) {
      last().drop()
      last().open()
      vi.advanceTimersByTime(1000)
    }
    expect(seen.mock.calls.length).toBeLessThanOrEqual(3)
    vi.advanceTimersByTime(10_000)
    expect(seen.mock.calls.length).toBeGreaterThanOrEqual(3)
    expect(seen.mock.calls.every(([event]) => event.reason === 'index')).toBe(true)
  })

  it('stops retrying once disconnected (unmount, another vault)', () => {
    const events = vaultEvents(() => 'notes', vi.fn())
    events.connect()
    last().fail()
    events.disconnect()
    vi.advanceTimersByTime(60_000)
    expect(FakeSource.opened).toHaveLength(1)

    // An error from a source already replaced changes nothing.
    events.connect()
    const old = last()
    events.disconnect()
    old.fail()
    vi.advanceTimersByTime(60_000)
    expect(FakeSource.opened).toHaveLength(2)
  })
})
