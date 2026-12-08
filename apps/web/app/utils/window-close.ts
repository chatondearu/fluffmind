import { getCurrentInstance, onBeforeUnmount } from 'vue'

// The desktop window (ADR-027) asks the page before it closes, since closing it ends the
// binary: every open editor saves what it holds, then an editor that cannot save asks whether
// to leave. The binary starts it with `__fluffmindClose.start()` and polls `state()`.

export interface CloseParticipant {
  /** Saves pending edits; resolves once nothing is in flight. */
  flush?: () => Promise<unknown>
  /** Resolves false to keep the window open (unsaved edits the user keeps). */
  confirm?: () => boolean | Promise<boolean>
}

/** `saving` and `asking` keep the window open; `close` and `stay` are the answer. */
export type CloseState = 'idle' | 'saving' | 'asking' | 'close' | 'stay'

const participants = new Set<CloseParticipant>()

/** Takes part in a window close for the calling component's life. */
export function onWindowClose(participant: CloseParticipant) {
  participants.add(participant)
  if (getCurrentInstance())
    onBeforeUnmount(() => participants.delete(participant))
}

export function closeHook(list: Set<CloseParticipant> = participants) {
  let state: CloseState = 'idle'
  async function run() {
    // A save that fails leaves its error on the page; the close does not wait for it again.
    await Promise.allSettled([...list].map(p => p.flush?.()))
    state = 'asking'
    for (const p of list) {
      if (p.confirm && !(await p.confirm()))
        return 'stay'
    }
    return 'close'
  }
  return {
    start(): CloseState {
      if (state !== 'saving' && state !== 'asking') {
        state = 'saving'
        run().then((answer) => { state = answer }, () => { state = 'close' })
      }
      return state
    },
    state: (): CloseState => state,
  }
}
