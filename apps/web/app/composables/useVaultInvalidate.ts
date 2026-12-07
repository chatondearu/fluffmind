export interface VaultInvalidateClientEvent {
  type: 'vault-invalidate'
  workspaceId: string
  reason: string
  noteId?: string
}

/**
 * Subscribe to vault invalidate events (client-only): Server-Sent Events on `/api/events`,
 * served by the Node server and the Rust front door alike (PLAN-043 R4a). The stream only
 * carries the active workspace; `workspaceId` reconnects it when that changes.
 * Call refresh from the caller when an event arrives.
 */
export function useVaultInvalidate(
  workspaceId: MaybeRefOrGetter<string>,
  onInvalidate: (event: VaultInvalidateClientEvent) => void,
) {
  let source: EventSource | undefined

  function connect() {
    if (!import.meta.client || !toValue(workspaceId))
      return

    // EventSource reconnects by itself after a dropped connection.
    source = new EventSource('/api/events')
    source.addEventListener('message', (event) => {
      try {
        const data = JSON.parse(String(event.data)) as VaultInvalidateClientEvent
        if (data.type === 'vault-invalidate')
          onInvalidate(data)
      }
      catch {
        // ignore non-JSON
      }
    })
  }

  function disconnect() {
    source?.close()
    source = undefined
  }

  if (import.meta.client) {
    onMounted(() => connect())
    onBeforeUnmount(() => disconnect())
    watch(() => toValue(workspaceId), () => {
      disconnect()
      connect()
    })
  }

  return { reconnect: connect, disconnect }
}
