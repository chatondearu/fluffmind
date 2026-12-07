---
title: "test(e2e): UI parity suite against the prototype, screenshot comparison in CI"
status: in-review
priority: P1
updated: 2026-12-07
---

Slice UI-0 of [[../../prd/PRD-044-ui-redesign|PRD-044]] (size **M**). Epic: [[epic-ui-redesign]].

## Goal

Make "the UI matches the prototype" provable (owner decision, 2026-12-07, "parité 1234"): a test-first parity suite that passes on the prototype today and gates every UI card on the app, screenshot comparison in CI, no silent deferral, owner checkpoints.

## Acceptance

- [x] Playwright (Chromium) suite in `e2e/parity/` with **one test per checklist item** of [[epic-ui-redesign]] § Definition of done = prototype parity (79 items); each test title starts with the item id, and each checklist line names that id.
- [x] Two targets: `prototype` (`file://`, every test passes) and `app` (`PARITY_APP_URL`, the SPA served by `fluffmind serve`; wired in CI by UI-1). `e2e/parity/status.json` maps item → card → `done`; an item is `fixme` on `app` until its card sets `done: true`.
- [x] **Done means it ran**: on `app`, only a not-done item may skip. A done item or screen whose instance shape (mode / lock) does not match the running instance **fails** (`shapeGate` in `parity.ts`); item specs contain no `test.skip`/`fixme`/`fail` of their own. Both proven by `meta.spec.ts`.
- [x] Known limit, written down: `page.clock` fakes the browser's time only. The R4b lockout is counted by the server, so `lock.lockout` on the app target needs a server-time hook or real waits (UI-8 acceptance).
- [x] Mobile rule (owner, 2026-12-07): primary controls at the bottom on mobile; `graph.mobile` asserts the filters panel **below** the graph; rule in root `DESIGN.md` and the epic, prototype violations listed there.
- [x] Shared selectors: roles, accessible names, tokens, and `data-testid`s added to the prototype (no behaviour change there).
- [x] Screenshot comparison of 10 key screens at 375 / 768 / 1440, fonts pinned, animations off, perceptual threshold; prototype baselines in `e2e/parity/__screenshots__/`; on `app` reported until the screen's card is done, then required.
- [x] `meta` tests keep the checklist, `status.json` and the tests in step (ticked ⇔ `done`).
- [x] CI job `parity-ui`: Chromium installed, prototype target always, app target once UI-1 sets `PARITY_APP_URL` (a notice says it waits for UI-1 until then), summary + report artifact.
- [x] `pnpm run test:parity`, `test:parity:update`, `test:parity:install`.
- [x] Every UI-1…UI-10 card is `blocked_by` this card and carries the parity-test and no-silent-deferral criteria; the epic has the owner checkpoints (after UI-3, after UI-6, UI-10 sign-off).
- [x] Root `AGENTS.md` UI rule: no silent deferral, ticked items name their passing parity test.
- [x] Prototype baselines committed (30 shots, rendered on Linux by the first CI run of `parity-ui`).
