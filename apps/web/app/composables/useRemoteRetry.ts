import { useEventListener } from '@vueuse/core'
import type { Ref } from 'vue'
import { getCurrentInstance, onBeforeUnmount, watch } from 'vue'

import type { RemoteFailure, RemoteStatus } from '../utils/remotes'
import { reopened } from './useVaultInvalidate'

const POLL_MS = 30_000

/**
 * A save the binary could not relay to a remote server (RS6, PRD-045 R3a): the edit stays in the
 * editor. Asks for the server's status (`GET /api/remotes`, a fresh probe) when the window gets
 * the focus back, when the vault's event stream opens again, and every 30 s while the server is
 * offline, then calls `retry` once it is `online`. The save names the same `expectedContentHash`,
 * so a change made there meanwhile is the usual 409. A signed-out server is never polled: it
 * stays signed out until the user signs in again (Settings → Servers).
 */
export function useRemoteRetry(vault: string, failure: Ref<RemoteFailure | null>, retry: () => void) {
  let timer: ReturnType<typeof setInterval> | undefined
  let checking = false

  async function check() {
    const server = failure.value?.server.id
    if (!server || checking) return
    checking = true
    try {
      const servers = await $fetch<{ id: string, status: RemoteStatus }[]>('/api/remotes')
      if (failure.value && servers.find(s => s.id === server)?.status === 'online') retry()
    }
    catch {
      // The local binary itself did not answer: the next check asks again.
    }
    finally {
      checking = false
    }
  }

  watch(failure, (f) => {
    clearInterval(timer)
    timer = f?.reason === 'offline' ? setInterval(() => void check(), POLL_MS) : undefined
  })
  watch(() => reopened[vault], () => void check())
  if (typeof window !== 'undefined') useEventListener(window, 'focus', () => void check())
  if (getCurrentInstance()) onBeforeUnmount(() => clearInterval(timer))

  return { check }
}
