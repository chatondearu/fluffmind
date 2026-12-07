---
title: "epic: UI/UX redesign — Notion look, Obsidian navigation, for Markdown vaults"
status: backlog
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r4a-spa-front-door]
---

PRD: [[../../prd/PRD-044-ui-redesign|PRD-044]] · Visual brief: `packages/design-system/DESIGN.md` · Prototype: `prototypes/ui-redesign/` (temporary) · Sibling epic: [[epic-rust-core]]

## Goal

One calm, accessible UI for opening, editing and browsing Markdown vaults (Foam project vaults, agent memory): Notion's visual language and editor, Obsidian's navigation (file explorer, tabs, quick switcher, graph, backlinks), the same shell for a solo laptop and a VPS team.

## Timing

Starts after Rust-core **R4a** (the UI becomes an SPA served by the binary), so the auth middleware, session composable, WebSocket and server-rendered note HTML are not redone twice. Slices with auth screens also wait for their Rust slice (R4b lock, R5a team, R6 tokens). The prototype is reviewed by the owner before UI-1 starts.

## Slices, in order

Sizes: S ≤ 1 day, M 2–5 days, L 1–2 weeks.

| # | Card | Size | Blocked by |
| - | ---- | ---- | ---------- |
| UI-1 | [[ui-redesign-1-tokens]] | M | R4a |
| UI-2 | [[ui-redesign-2-components]] | M | UI-1 |
| UI-3 | [[ui-redesign-3-app-shell]] | L | UI-2 |
| UI-4 | [[ui-redesign-4-command-palette]] | M | UI-3 |
| UI-5 | [[ui-redesign-5-note-page]] | L | UI-3 |
| UI-6 | [[ui-redesign-6-graph]] | M | UI-3 |
| UI-7 | [[ui-redesign-7-boards]] | S | UI-3 |
| UI-8 | [[ui-redesign-8-lock-onboarding]] | M | UI-3, R4b |
| UI-9 | [[ui-redesign-9-settings-team]] | L | UI-3, R5a, R6 |
| UI-10 | [[ui-redesign-10-cleanup]] | S | UI-1…UI-9 |

UI-4…UI-7 can run in parallel once UI-3 is done. Rule from PLAN-043: UI work runs alongside Rust slices and targets the API contract shared by both stacks.

## Definition of done for every slice

- [ ] Its routes pass `cda-design-loop` at **375 / 768 / 1440** against `packages/design-system/DESIGN.md` (pass the path explicitly; the root `DESIGN.md` is architecture): PASS or PASS_WITH_NITS, screenshots in the PR. SKIP_VISUAL does not count as done.
- [ ] A11y: keyboard-only walk-through of the slice's flows, visible focus everywhere, no axe-core serious/critical issue on its routes, both themes.
- [ ] No new hex colour or arbitrary `bg-[…]`/`text-[…]` in `apps/web` or `packages/editor-blocks` (tokens only).
- [ ] `pnpm lint`, `pnpm typecheck`, the SPA build and the existing tests green.

## Acceptance

- [ ] Every slice card above is `done`.
- [ ] PRD-044 success metrics checked and written in the PRD; PRD-044 → shipped.
- [ ] `prototypes/ui-redesign/` deleted (UI-10).
