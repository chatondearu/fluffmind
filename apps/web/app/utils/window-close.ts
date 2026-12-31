import { getCurrentInstance, onBeforeUnmount, ref } from 'vue'

// The desktop window (ADR-027) asks the page before it closes, since closing it ends the
// binary: every open editor saves what it holds; if any still holds edits the file does not (a
// failed save, a 409, a file that cannot be saved as it is), the user chooses "Close anyway" or
// "Stay" (WindowCloseDialog). The binary starts it with `__fluffmindClose.start()` and polls
// `state()`. The Android app uses `save()` / `saved()` when it is left.

export interface CloseParticipant {
  /** Saves pending edits; resolves once nothing is in flight. */
  flush?: () => Promise<unknown>
  /** After the flush: true while the editor holds edits its file does not. */
  unsaved?: () => boolean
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

const leaving = new Set<Promise<unknown>>()

/** The save an editor going away started: a close or a `save()` waits for it too. */
export function lastSave(save: Promise<unknown>) {
  const settled: Promise<unknown> = save.catch(() => {}).then(() => leaving.delete(settled))
  leaving.add(settled)
}

/** Shown by WindowCloseDialog while the close waits for the user. */
export const closeQuestion = ref(false)
let answer: ((close: boolean) => void) | null = null

/** The user's answer; a dialog that goes away unanswered answers false (stay). */
export function answerClose(close: boolean) {
  answer?.(close)
  answer = null
  closeQuestion.value = false
}

function askUser(): Promise<boolean> {
  answer?.(false)
  closeQuestion.value = true
  return new Promise((resolve) => {
    answer = resolve
  })
}

export function closeHook(list: Set<CloseParticipant> = participants, ask: () => Promise<boolean> = askUser) {
  let state: CloseState = 'idle'
  const flushAll = () => Promise.allSettled([...leaving, ...[...list].map(async p => p.flush?.())])
  async function run(): Promise<CloseState> {
    await flushAll()
    if (![...list].some(p => p.unsaved?.()))
      return 'close'
    state = 'asking'
    return (await ask()) ? 'close' : 'stay'
  }
  let saves = 0
  return {
    // The Android app, when it is left: saves without asking anything, `saved()` once nothing
    // is in flight (card android-6). A save that failed keeps its text in the editor.
    save() {
      saves++
      void flushAll().then(() => { saves-- })
    },
    saved: (): boolean => saves === 0 && leaving.size === 0,
    start(): CloseState {
      if (state !== 'saving' && state !== 'asking') {
        state = 'saving'
        // A bug here must not lose edits: stay (the window's own timeout still closes it).
        run().then((next) => { state = next }, () => { state = 'stay' })
      }
      return state
    },
    state: (): CloseState => state,
  }
}
