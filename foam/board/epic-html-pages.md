---
title: "epic: vault HTML pages, sandboxed, then edit, share and a bridge"
status: backlog
priority: P2
updated: 2026-12-15
---

PRD: [[../prd/PRD-051-html-pages-and-sharing|PRD-051]] ·
ADR: [[../decisions/ADR-033-html-pages-sandbox|ADR-033]] (proposed) · Research:
[[../research/html-pages-and-sharing|HTML pages and sharing]] § Decisions (maintainer 2026-12-14; H15b 2026-12-15)

## Goal

A vault `.html` / `.htm` file runs in the app without the session, then can be edited, shared
read-only, and later given a bridge. First slice is the viewer (H9a).

## Gate

Maintainer answers H1a–H14a (2026-12-14) and H15b (2026-12-15) are in PRD-051 § Decisions. No
open question blocks a card. ADR-033 stays `proposed` until a slice ships it.

## Slices, in order

Sizes: S ≤ 1 day, M 2–5 days, L 1–2 weeks.

| # | Card | Size | Blocked by | Side |
| - | ---- | ---- | ---------- | ---- |
| 1 | [[html-pages-view]] | M | — | server + SPA (tree entry, route, CSP, iframe) |
| 2 | [[html-pages-edit]] | S | html-pages-view | SPA CodeMirror HTML + save route; amends ADR-030 in that PR |
| 3 | [[html-pages-share]] | M | html-pages-view | server public link (H10 a+b, H15b) + wrapper chrome |
| 4 | [[html-pages-bridge]] | L | html-pages-view | server + SPA (H2b grants, H6b storage quota) |

Edit and share both wait on the viewer. They do not wait on each other. The bridge is last: it
is not in the first slice, and public pages never get it.

## Acceptance

- [ ] All four slices `done`.
- [ ] ADR-033 `accepted` once the viewer matches it (later slices amend this ADR in their PR if
      they change a rule).
- [ ] PRD-051 success metrics that were measured are written in the PRD.

## Deferred work

- Anonymous write (H11a), folder or file grants for accounts (H12a), publishing a note as a page,
  and a second origin (ADR-026, ADR-027) are non-goals in PRD-051. No cards.
- The research row `html-pages-codemirror` is [[html-pages-edit]], not a separate card (H7b).
- A user guide for public links belongs on [[html-pages-share]] when that card is done. No
  separate card.
