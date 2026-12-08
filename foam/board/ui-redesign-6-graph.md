---
title: "feat(web): graph view with filters, colour by tag and a keyboard list"
status: in-review
priority: P2
updated: 2026-12-08
blocked_by: [rust-core-r4a-spa-front-door, ui-redesign-0-parity-suite, ui-redesign-3-app-shell]
---

Slice UI-6 of [[../../prd/PRD-044-ui-redesign|PRD-044]] (size **M**). Epic: [[epic-ui-redesign]]. PR: [#191](https://github.com/chatondearu/fluffmind/pull/191) (ADR-023: plain SVG, `v-network-graph` removed).

## Goal

Global graph (wireframe 3) and the local graph component used by the right rail, styled with tokens, usable without a mouse.

## Prototype reference

Match the prototype graph `#/v/handbook/graph` (default, filtered by text, tag `process`, colour by folder, orphans hidden, zoomed) and the local graph in a note's right rail. Parity items: [[epic-ui-redesign]] § Graph. The `cda-design-loop` pass compares these states with the app at 375/768/1440, both themes.

## Acceptance

- [ ] Filters panel: text filter (dims non-matches), tag, folder, show orphans, colour by tag / folder / none; zoom in/out/fit buttons.
- [ ] Current note in `primary`; tag colours from the `tags` tokens (same colour as the chips); hover highlights links.
- [ ] Height follows the viewport (no fixed 70vh); panel stacks below the graph on mobile (owner, 2026-12-07: mobile controls at the bottom, root `DESIGN.md`).
- [ ] A11y: the canvas has a text label; a "Linked notes" list with the same data is reachable by keyboard; under `prefers-reduced-motion` the layout settles without animation.
- [ ] Keep `v-network-graph` unless it blocks a requirement (then a short ADR).
- [ ] `cda-design-loop` at 375/768/1440 on `/v/<vault>/graph` with and without filters, both themes: PASS or PASS_WITH_NITS.
- [ ] Starts only after owner checkpoint 1 ([[epic-ui-redesign]] § Owner checkpoints).
- [ ] **Parity tests**: this card's items and the `graph` screen in `e2e/parity/status.json` set `done: true` and pass on the `app` target (`pnpm run test:parity --grep @ui-redesign-6-graph`); each ticked epic checklist line names its passing test id.
- [ ] **No silent deferral**: anything in this card's prototype reference that is not shipped has a new card linked from [[epic-ui-redesign]] § Deferred work; review blocks otherwise.
- [ ] **Owner checkpoint 2** (once UI-4, UI-5 and this card are merged): demo of the note page, palette and graph next to the prototype, owner "OK" recorded in [[epic-ui-redesign]] § Owner checkpoints. UI-7…UI-9 do not start before it.
