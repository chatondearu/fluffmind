---
title: "test(web): graph-layout 5 000-note timing test is reliable under load"
status: review
priority: P2
updated: 2026-12-13
blocked_by: []
---

From [[ui-redesign-6-graph|UI-6]] (epic [[epic-ui-redesign]] § Deferred work). Size S. Maintainer
request, 2026-12-13. Test code only; `utils/graph-layout.ts` unchanged. PR: "test(web): graph-layout
timing test measures CPU time".

## Goal

The 5 000-note layout test fails only when the layout really got slower, never because the host is busy.

## Problem

`apps/web/app/utils/graph-layout.test.ts`, test `layout > lays out 5000 notes with d3-force in under
2 s (10 s on CI)`, times `layout(ids, edges)` on 5 000 notes (about two links each) with
`performance.now()` and expects less than **2 000 ms** locally, **10 000 ms** when `CI` is set. It
takes about 0.2 s alone; before the step cap (`layoutTicks`) it took about 4 s.

On a loaded host (several workers running builds and Playwright in parallel) the wall time goes past
2 s and the test fails: seen in most beta.7 workers on 2026-12-13. It passes alone and in CI (where
the bound is 10 s). A red `pnpm test` that is not a regression costs a re-run each time and teaches
people to ignore it.

The sibling test `bounds the work for large vaults` already pins the step count exactly
(`layoutTicks(5000) === 18`, `layoutTicks(5000) * 5000 <= 300 * SMALL_GRAPH`), so the timing test
only guards against a slower step (a d3-force upgrade, a costlier force, an O(n²) pass added
outside the ticks).

## Options to decide (owner)

- **(a) Measure CPU time or count operations instead of wall time.** `process.cpuUsage()` around the
  call ignores time the process waits for a core, the main cause here; or count force evaluations /
  ticks through a hook. Pro: same test, same place, no new job. Con: CPU time still grows a little
  under load (cache, frequency scaling) and includes the GC; an operation count does not see a
  slower step at all (it duplicates the step-count test) unless it counts work inside a step, which
  needs a hook in `graph-layout.ts`.
- **(b) Relative bound against a calibration run.** Time a fixed small workload (e.g. the same
  layout on 300 notes) in the same test, then expect the 5 000-note run under k × that. Pro: scales
  with the host's speed and load at that moment; keeps catching a slower step. Con: load can change
  between the two runs (noise both ways); k needs tuning; harder to read when it fails.
- **(c) Separate perf job or tag.** Skip it in the default `pnpm test` (e.g. `it.skipIf(!process.env.PERF)`
  or a `*.perf.test.ts` file excluded from `vitest run`) and run it in a CI step on its own. Pro:
  local runs never flake; CI runs it on a quiet runner. Con: a regression shows only in CI; one more
  script/step to keep; shared CI runners are noisy too (2.6 s measured), so the CI bound stays loose.
- **(d) Raise the bound** (e.g. 10 s everywhere). Pro: one-line change. Con: 10 s only catches a
  ~50× slowdown from 0.2 s; it misses the 5× this card asks for, and a heavier host load can still
  pass it.

**Recommendation: (a) with `process.cpuUsage()`** (user + system time of the call), bound around
1.5 s locally: it removes the waiting-for-a-core cause with the smallest diff and keeps the test where
it is. If 20 loaded runs still flake, add (b)'s calibration on top. Owner decides.

## Decision (maintainer, 2026-12-13)

**(a)**: measure the process's CPU time (`process.cpuUsage()` delta, user + system) instead of wall
time. Shipped as: bound **3.5 s** of CPU time locally, **7 s** when `CI` is set (CI runners are
slower; there it only guards against a gross regression, the step count stays the exact check); the
test's timeout raised to 60 s as a hang guard only.

Measured on the dev host (16 cores), in the full `@fluffmind/web` suite: the call costs **1.6–2.2 s**
of CPU time, not the 0.2 s quoted above (that was wall time of an earlier, lighter run). Under load
(load average ~11–20, 5 parallel `pnpm test --force` plus `cargo test --no-run`, `pnpm lint` and
`pnpm typecheck` at the start): 20 runs in a row at **1817–2099 ms** CPU while wall time ranged
**3.2–18.4 s** (the old 2 s wall bound would have failed all 20); the loaders' own runs of the same
test (~100 more samples) stayed at 1765–2168 ms. A deliberate **5× the steps** (`layoutTicks(n) * 5`
in `largeLayout`, not committed) took **4.3–6.5 s** and fails the bound. Repeating the call 5 times
is not a fair proof: later calls are JIT-warm and cost less (5 calls: 4.9 s cold, 3.3 s after a
warm-up).

## Acceptance

- [x] Owner picked an option (noted here with the date).
- [x] The test passes **20 runs in a row** on this host while **6 `pnpm test`** run in parallel
      (closest under the worker guard: each run next to 3–5 background `pnpm test --force`, re-launched
      every round; numbers above).
- [x] It still fails on a **5× slowdown**: proved in a local run with a deliberate slowdown (5× the
      ticks), not committed; the run's output pasted in the PR.
- [ ] `pnpm test`, `pnpm lint`, `pnpm typecheck` green; CI green.

## Same decision for the editor-blocks 2 000-line test (orchestrator, 2026-12-13)

`packages/editor-blocks/src/code-block.test.ts` "renders a 2 000-line block, every line numbered"
(from #292) had no explicit bound, only wall-clock limits: `vi.waitFor`'s default 1 s and the 5 s
test timeout, which a loaded host exceeded ("Test timed out in 5000ms"). It now measures CPU time
from mount until the highlight layer shows: bound **4 s** locally, **8 s** with `CI`; the wait is
30 s and the timeout 60 s, hang guards only. Measured on the dev host (26 runs, quiet and next to
3–5 parallel `pnpm test --force`): **1.4–2.5 s** CPU while wall time reached **15.6 s**. A
deliberate **5× the lines** (10 000, not committed): **5.7–10.0 s** CPU (5 runs), fails.

Seen under the same load, not fixed here: `apps/web` `utils/source-view/source-editor.test.ts`
"shows the text, then the editor…" fails on `vi.waitFor`'s default 1 s while the CodeMirror chunk
loads (2 of ~15 loaded `pnpm test` runs).
