/** What a failed `POST …/sync/snapshot` means: a 429 is a wait (not an error), anything else a failure. */
export type SnapshotRefusal = { kind: 'wait', seconds: number } | { kind: 'failed' }

export function snapshotRefusal(error: unknown): SnapshotRefusal {
  const e = error as { statusCode?: number, status?: number, data?: { retryAfter?: number } } | null
  if ((e?.statusCode ?? e?.status) === 429) {
    const n = e?.data?.retryAfter
    return { kind: 'wait', seconds: typeof n === 'number' && n > 0 ? n : 10 }
  }
  return { kind: 'failed' }
}
