# ADR-023 — The graph is a plain SVG with the prototype's layout (no v-network-graph)

- **Status**: accepted
- **Date**: 2026-12-08
- **Tags**: #ui #graph

## Context

The graph view used `v-network-graph` (its `ForceLayout` over `d3-force`), with a live,
animated simulation. Slice UI-6 of [[../../prd/PRD-044-ui-redesign|PRD-044]] must match the
validated prototype, checked by the parity suite (`e2e/parity/graph-board.spec.ts`, screen
`graph`). Its card says: keep `v-network-graph` unless it blocks a requirement. It blocks four:

- the zoom buttons change the SVG `viewBox` (the `graph.zoom` test reads it back); the library
  zooms with a transform on an inner group and has no `viewBox`;
- each node is a group with a test id, a circle and a label under it, the current note's
  circle in `primary` from CSS; the library draws nodes, labels and styles its own way;
- under `prefers-reduced-motion` the layout must settle without animation, and the screenshot
  comparison (1 % of pixels) needs the prototype's exact positions, not a simulation of its own;
- hover highlights a node's links with a CSS class; click (not double-click) opens the note.

## Decision

`components/GraphView.vue` draws a plain SVG: lines, then one `<g data-testid="graph-node">`
per note (circle sized by link count, label, `<title>`). `utils/graph-layout.ts` holds the
prototype's force layout (repulsion, springs, gravity, 300 steps from a circle), computed once
before the first paint, and the prototype's `viewBox` and zoom steps. Notes are laid out sorted
by id: the layout depends on the order, the core lists notes by id, and the prototype was
changed to sort the same way (one line, owner-approved through the orchestrator, 2026-12-08;
baselines re-rendered), so both draw the same picture. Above 300 notes, the O(n²) steps would
block the page: the layout switches to `d3-force` (already a dependency), run synchronously with
fewer steps as the vault grows (`layoutTicks`: ⌈300 × 300 / n⌉, cooled to d3's `alphaMin` in
that many), so its cost stays about that of 300 notes. The whole vault is laid out once; the
filters (tag, orphans, text) only hide or dim notes over those positions, and the `viewBox`
fits the notes shown. Above 300 shown notes, labels appear from zoom 2 (and always on the
hovered and current note); a hover redraws only the lit links (`v-memo` on nodes, links and the
list). Measured on a 5000-note vault (review of #191): layout 4 s → ~0.3 s, a filter change
≤ 0.22 s, a hover ~60 ms. `v-network-graph` is removed from `apps/web`.

## Alternatives considered

| Alternative | Why rejected |
| ----------- | ------------ |
| Keep `v-network-graph`, adapt the parity tests to its transform and node markup | Weakens the parity tests (the definition of done) for one target; still no `viewBox`, no prototype positions, an animated layout |
| `d3-force` for every size | Different positions from the prototype: the `graph` screenshot cannot pass |
| Keep the prototype's data order | The app has no such order; the core lists notes by id |

## Consequences

- **Positive**: one dependency less; no animation (reduced motion holds by construction); the
  graph matches the prototype pixel for pixel on the test vault; the whole graph is ~150 lines
  the team owns, styled with tokens.
- **Negative**: no pan or drag (the prototype has none); zoom is three buttons, not the wheel. A
  filtered graph keeps the whole vault's positions where the prototype lays the filtered notes
  out again (same picture unfiltered). A large vault's layout is coarser (fewer steps).
- **Constraint**: a change of the layout or of its order changes the `graph` screenshots; the
  prototype and `utils/graph-layout.ts` move together until UI-10 deletes the prototype.

## References

- `apps/web/app/components/GraphView.vue`, `apps/web/app/utils/graph-layout.ts` (+ test)
- `prototypes/ui-redesign/app.js` `graphData`, `layout`, `drawGraph`
- [[../board/ui-redesign-6-graph|UI-6 card]], [[../board/epic-ui-redesign|epic]] § Graph
