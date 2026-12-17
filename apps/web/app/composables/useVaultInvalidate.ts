import type { MaybeRefOrGetter } from 'vue'
import { onBeforeUnmount, onMounted, reactive, toValue, watch } from 'vue'

export interface VaultInvalidateClientEvent {
  type: 'vault-invalidate'
  workspaceId: string
  /**
   * `note-write` (`noteId`), `attachment` (`path`, ADR-026), `moved` (`path` to `to`, a folder
   * when `folder`: ADR-028 § 7), `sync` (a sync target's status changed: `target`, ADR-031 § 2),
   * `snapshot` (a Git snapshot ran, ADR-035 § 6) or `index` (anything else).
   */
  reason: string
  noteId?: string
  path?: string
  to?: string
  folder?: boolean
  target?: string
}

/** The first wait before reconnecting a closed stream, doubled each time up to `MAX_RETRY_MS`. */
const FIRST_RETRY_MS = 1000
const MAX_RETRY_MS = 30_000
/** At most one full refresh this often: a stream that keeps reopening does not refetch each time. */
const REFRESH_GAP_MS = 10_000

/** Per vault, bumped each time its stream opens again after an error: a refused remote save retries (RS6). */
export const reopened = reactive<Record<string, number>>({})

/**
 * One vault's event stream that comes back by itself (`useVaultInvalidate`). An `EventSource`
 * retries a dropped stream on its own, but stops for good after an HTTP error (a 502 from an
 * offline remote, a 503) or an answer that is not an event stream (ADR-025 § 7): then this
 * opens a new one after 1 s, doubling to 30 s, back to 1 s once a stream opens. Once a stream
 * opens again after an error, `onInvalidate` gets reason `index` so the page refetches what it
 * missed: at once, or `REFRESH_GAP_MS` after the last one (never dropped).
 */
export function vaultEvents(
  vault: () => string,
  onInvalidate: (event: VaultInvalidateClientEvent) => void,
) {
  let source: EventSource | undefined
  let retry: ReturnType<typeof setTimeout> | undefined
  let delay = FIRST_RETRY_MS
  let dropped = false
  let refreshed = Number.NEGATIVE_INFINITY
  let refresh: ReturnType<typeof setTimeout> | undefined

  function refreshIndex(workspaceId: string) {
    if (refresh)
      return
    const run = () => {
      refresh = undefined
      refreshed = Date.now()
      onInvalidate({ type: 'vault-invalidate', workspaceId, reason: 'index' })
    }
    const wait = refreshed + REFRESH_GAP_MS - Date.now()
    if (wait <= 0)
      run()
    else
      refresh = setTimeout(run, wait)
  }

  function connect() {
    const workspaceId = vault()
    if (!workspaceId)
      return

    const current = new EventSource(vaultApi(workspaceId, 'events'))
    source = current
    current.addEventListener('open', () => {
      delay = FIRST_RETRY_MS
      if (!dropped)
        return
      dropped = false
      reopened[workspaceId] = (reopened[workspaceId] ?? 0) + 1
      refreshIndex(workspaceId)
    })
    current.addEventListener('message', (event) => {
      delay = FIRST_RETRY_MS
      try {
        const data = JSON.parse(String(event.data)) as VaultInvalidateClientEvent
        if (data.type === 'vault-invalidate')
          onInvalidate(data)
      }
      catch {
        // ignore non-JSON
      }
    })
    current.addEventListener('error', () => {
      if (source !== current)
        return
      dropped = true
      if (current.readyState !== EventSource.CLOSED)
        return
      current.close()
      source = undefined
      retry = setTimeout(connect, delay)
      delay = Math.min(delay * 2, MAX_RETRY_MS)
    })
  }

  function disconnect() {
    clearTimeout(retry)
    clearTimeout(refresh)
    retry = undefined
    refresh = undefined
    source?.close()
    source = undefined
    delay = FIRST_RETRY_MS
    dropped = false
    refreshed = Number.NEGATIVE_INFINITY
  }

  return { connect, disconnect }
}

/**
 * Subscribe to vault invalidate events (client-only): Server-Sent Events on `/api/events`,
 * served by the Rust front door (PLAN-043 R4a; a remote vault's relayed by it, RS4). The stream
 * carries one vault (`?vault=`, UI-3); a new `vault` reconnects it, and a stream that fails
 * comes back by itself (`vaultEvents`).
 * Call refresh from the caller when an event arrives.
 */
export function useVaultInvalidate(
  vault: MaybeRefOrGetter<string>,
  onInvalidate: (event: VaultInvalidateClientEvent) => void,
) {
  const events = vaultEvents(() => toValue(vault), onInvalidate)

  function connect() {
    if (import.meta.client)
      events.connect()
  }

  if (import.meta.client) {
    onMounted(() => connect())
    onBeforeUnmount(() => events.disconnect())
    watch(() => toValue(vault), () => {
      events.disconnect()
      connect()
    })
  }

  return { reconnect: connect, disconnect: events.disconnect }
}
