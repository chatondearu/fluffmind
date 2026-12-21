// Line diff of the History panel (card history-4): Myers' O(ND) algorithm, no dependency.

export interface DiffLine { kind: 'same' | 'removed' | 'added', text: string }

/** Over this size (either side, in bytes) the panel shows the text without a diff. */
export const MAX_DIFF_BYTES = 1024 * 1024
// shortcut: past this many changed lines the changed middle shows as all removed, then all
// added (still correct, not minimal): the trace grows with its square. A linear-space Myers
// if long rewrites must read line by line.
const MAX_EDITS = 2000

export function tooLargeToDiff(...texts: string[]): boolean {
  return texts.some(text => new TextEncoder().encode(text).length > MAX_DIFF_BYTES)
}

/** `before` → `after`, line by line: `removed` is only in `before`, `added` only in `after`. */
export function diffLines(before: string, after: string): DiffLine[] {
  const a = before.split('\n')
  const b = after.split('\n')
  // Both ending in a newline: no empty last line to show.
  if (a.at(-1) === '' && b.at(-1) === '') {
    a.pop()
    b.pop()
  }
  let start = 0
  while (start < a.length && start < b.length && a[start] === b[start]) start++
  let end = 0
  while (end < a.length - start && end < b.length - start && a[a.length - 1 - end] === b[b.length - 1 - end]) end++
  const same = (text: string): DiffLine => ({ kind: 'same', text })
  const left = a.slice(start, a.length - end)
  const right = b.slice(start, b.length - end)
  return [
    ...a.slice(0, start).map(same),
    ...(myers(left, right) ?? [
      ...left.map((text): DiffLine => ({ kind: 'removed', text })),
      ...right.map((text): DiffLine => ({ kind: 'added', text })),
    ]),
    ...a.slice(a.length - end).map(same),
  ]
}

function myers(a: string[], b: string[]): DiffLine[] | null {
  const n = a.length
  const m = b.length
  const max = Math.min(n + m, MAX_EDITS)
  const offset = max + 1
  // `v[offset + k]`: the furthest x reached on diagonal k; `trace[d]`: it before step d.
  const v = new Int32Array(2 * max + 3)
  const trace: Int32Array[] = []
  for (let d = 0; d <= max; d++) {
    trace.push(v.slice(offset - d, offset + d + 1))
    for (let k = -d; k <= d; k += 2) {
      let x = k === -d || (k !== d && v[offset + k - 1]! < v[offset + k + 1]!) ? v[offset + k + 1]! : v[offset + k - 1]! + 1
      let y = x - k
      while (x < n && y < m && a[x] === b[y]) {
        x++
        y++
      }
      v[offset + k] = x
      if (x >= n && y >= m) return backtrack(a, b, trace)
    }
  }
  return null
}

function backtrack(a: string[], b: string[], trace: Int32Array[]): DiffLine[] {
  const out: DiffLine[] = []
  let x = a.length
  let y = b.length
  for (let d = trace.length - 1; d > 0; d--) {
    const at = (k: number) => trace[d]![k + d]!
    const k = x - y
    const from = k === -d || (k !== d && at(k - 1) < at(k + 1)) ? k + 1 : k - 1
    const fromX = at(from)
    const fromY = fromX - from
    while (x > fromX && y > fromY) {
      out.push({ kind: 'same', text: a[--x]! })
      y--
    }
    if (x === fromX) out.push({ kind: 'added', text: b[--y]! })
    else out.push({ kind: 'removed', text: a[--x]! })
  }
  while (x > 0 && y > 0) {
    out.push({ kind: 'same', text: a[--x]! })
    y--
  }
  return out.reverse()
}
