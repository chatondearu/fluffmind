---
title: "epic: vault HTML pages, sandboxed, then edit, share and a bridge"
status: backlog
priority: P2
updated: 2026-12-17
---

PRD: [[../prd/PRD-051-html-pages-and-sharing|PRD-051]] ·
ADR: [[../decisions/ADR-033-html-pages-sandbox|ADR-033]] (accepted 2026-12-17) · Plan:
[[../plans/PLAN-051-html-pages|PLAN-051]] · Research:
[[../research/html-pages-and-sharing|HTML pages and sharing]] § Decisions (maintainer 2026-12-14; H15b 2026-12-15)

## Goal

A vault `.html` / `.htm` file runs in the app without the session, then can be edited, shared
read-only, and later given a bridge. First slice is the viewer (H9a).

## Gate

Maintainer answers H1a–H14a (2026-12-14) and H15b (2026-12-15) are in PRD-051 § Decisions. No
open question blocks the viewer. ADR-033 is `accepted` (maintainer 2026-12-17). Share, bridge
and storage list details PRD-051 does not set under "Open at intake" on their card.

## Slices, in order

Sizes: S ≤ 1 day, M 2–5 days, L 1–2 weeks. One PR per card.

| # | Card | Issue | Size | Blocked by | Side |
| - | ---- | ----- | ---- | ---------- | ---- |
| 1 | [[html-pages-view]] | #376 | M | — | server + SPA (tree entry, route, CSP, iframe) |
| 2 | [[html-pages-edit]] | #377 | S | html-pages-view | SPA CodeMirror HTML + save route; amends ADR-030 in that PR |
| 3 | [[html-pages-share]] | #378 | M | html-pages-view | server public link (H10 a+b, H15b) + wrapper chrome |
| 4 | [[html-pages-bridge]] | #379 | M | html-pages-view | SPA + server (H2b grants) |
| 5 | [[html-pages-storage]] | #380 | M | html-pages-bridge | server + SPA (H6b storage quota) |

Edit, share and bridge each wait on the viewer only. They do not wait on each other. The L
bridge slice is split in two PRs (2026-12-17): bridge, then storage. Neither is in the first
slice, and public pages never get them.

## Acceptance

- [ ] All five slices `done`.
- [x] ADR-033 `accepted` (maintainer 2026-12-17; later slices amend this ADR in their PR if they
      change a rule).
- [ ] PRD-051 success metrics that were measured are written in the PRD.

## Deferred work

- Desktop window and WebKitGTK checks, and what a page's downloads do there:
  [[html-pages-desktop-window]].
- Anonymous write (H11a), folder or file grants for accounts (H12a), publishing a note as a page,
  and a second origin (ADR-026, ADR-027) are non-goals in PRD-051. No cards.
- The research row `html-pages-codemirror` is [[html-pages-edit]], not a separate card (H7b).
- A user guide for public links belongs on [[html-pages-share]] when that card is done. No
  separate card.
- A 404 or 429 inside a public link's frame shows as a blank frame:
  [[html-pages-share-frame-error]].
- Minor review findings of PR #418 (guide on a repointed vault, links after a crash-recovered
  folder move, weak HEAD test): [[html-pages-share-review-minors]].
- Creating a new `.html` file from the app, and rename / move / delete of a page from the tree,
  are not asked by PRD-051. No card until the maintainer asks.
