export interface VaultInvalidateClientEvent {
  type: 'vault-invalidate'
  workspaceId: string
  reason: string
  noteId?: string
}

/**
 * Subscribe to vault invalidate events (client-only): Server-Sent Events on `/api/events`,
 * served by the Node server and the Rust front door alike (PLAN-043 R4a). The stream
 * carries one vault (`?vault=`, UI-3); a new `vault` reconnects it.
 * Call refresh from the caller when an event arrives.
 */
export function useVaultInvalidate(
  vault: MaybeRefOrGetter<string>,
  onInvalidate: (event: VaultInvalidateClientEvent) => void,
) {
  let source: EventSource | undefined

  function connect() {
    if (!import.meta.client || !toValue(vault))
      return

    // EventSource reconnects by itself after a dropped connection.
    source = new EventSource(vaultApi(toValue(vault), 'events'))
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
    watch(() => toValue(vault), () => {
      disconnect()
      connect()
    })
  }

  return { reconnect: connect, disconnect }
}
