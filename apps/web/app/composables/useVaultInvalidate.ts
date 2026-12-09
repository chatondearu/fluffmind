import type { MaybeRefOrGetter } from 'vue'
import { onBeforeUnmount, onMounted, toValue, watch } from 'vue'

export interface VaultInvalidateClientEvent {
  type: 'vault-invalidate'
  workspaceId: string
  reason: string
  noteId?: string
}

/** The first wait before reconnecting a closed stream, doubled each time up to `MAX_RETRY_MS`. */
const FIRST_RETRY_MS = 1000
const MAX_RETRY_MS = 30_000

/**
 * One vault's event stream that comes back by itself (`useVaultInvalidate`). An `EventSource`
 * retries a dropped stream on its own, but stops for good after an HTTP error (a 502 from an
 * offline remote, a 503) or an answer that is not an event stream (ADR-025 § 7): then this
 * opens a new one after 1 s, doubling to 30 s, back to 1 s after a message. Once a stream opens
 * again after an error, `onInvalidate` gets reason `index` so the page refetches what it missed.
 */
export function vaultEvents(
  vault: () => string,
  onInvalidate: (event: VaultInvalidateClientEvent) => void,
) {
  let source: EventSource | undefined
  let retry: ReturnType<typeof setTimeout> | undefined
  let delay = FIRST_RETRY_MS
  let dropped = false

  function connect() {
    const workspaceId = vault()
    if (!workspaceId)
      return

    const current = new EventSource(vaultApi(workspaceId, 'events'))
    source = current
    current.addEventListener('open', () => {
      if (!dropped)
        return
      dropped = false
      onInvalidate({ type: 'vault-invalidate', workspaceId, reason: 'index' })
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
    retry = undefined
    source?.close()
    source = undefined
    delay = FIRST_RETRY_MS
    dropped = false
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
