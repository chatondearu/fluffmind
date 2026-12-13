---
title: "epic: reorganise the file tree (context menu, drag and drop, links that follow)"
status: backlog
priority: P1
updated: 2026-12-11
---

PRD: [[../../prd/PRD-047-tree-move|PRD-047]] · ADR: [[../decisions/ADR-028-link-rewrite-on-move|ADR-028]] (accepted)

## Goal

Like Obsidian / Notion: right-click (or `⋯`, or long press) a note or folder row for Move to…,
Rename, New note / folder here, Open in split, Copy link, Delete; drag a row onto a folder or the
vault root; and every link that pointed to the moved item still works, with no other byte changed
and one commit per move (owner D1a–D5a, 2026-12-09).

## Gate

Owner decisions D1a–D5a recorded in PRD-047 § 2 (2026-12-09). PRD-047 § 9 Q1–Q5 were answered
by the owner on 2026-12-09: Q1 capability flag and hide (M1b, M2, M3), Q2 = B frontmatter links
rewritten (M1b), Q3 rename by name only (M2), Q4 "Vault root" = first content root (M2, M3), Q5
"N links updated in M notes" with collateral rewrites (M2). Nothing is pending; ADR-028
`accepted`.

## Slices, in order

Sizes: S ≤ 1 day, M 2–5 days, L 1–2 weeks. One slice in progress at a time.

| # | Card | Size | Blocked by | Side |
| - | ---- | ---- | ---------- | ---- |
| M1a | [[tree-move-1a-guards]] | M | — | server (guards incl. `.git/` fix, `PUT` 409 `gone`, `unknown-files`, `moved` event) |
| M1b | [[tree-move-1b-relink]] | L | M1a | server (`relink.rs`, oracle, body links, transaction, journal, `relink` capability; frontmatter links reported in `skipped`) |
| M1c | [[tree-move-1c-frontmatter-links]] | M | M1b | server (frontmatter links patched in place, Q2 = B) |
| M2 | [[tree-move-2-context-menu]] | M | M1b, M1c | SPA (row menu, Move to…, Rename, New here, Delete, tabs follow) |
| M2b | [[tree-move-2b-remote-e2e]] | S | M2 | e2e (remote vault, `read` member) + axe |
| M3 | [[tree-move-3-drag-drop]] | M | M2 | SPA (drag and drop) + e2e + docs |

Supersedes [[ui-redesign-tree-folder-actions]] (D1a).

## Acceptance

- [ ] M1a, M1b, M1c, M2, M3 `done`.
- [x] PRD-047 § 10 metrics measured and written in the PRD (M3; PRD `shipped`; the owner's vault
      copy is the owner's check).
- [x] ADR-028 `accepted` (owner, 2026-12-09).
- [x] Root `AGENTS.md` (move routes, rewrite, refusals, `PUT` rule, events), `apps/web/AGENTS.md`
      (§ App shell: the row menu, drag and drop), user guide, `CHANGELOG.md`.

## Deferred work

- [[wikilink-heading-targets]]: the index keeps `#H` in wikilink targets, so `[[b#H]]` never
  resolves for backlinks and the graph; ADR-028's oracle cuts it for the rewrite only (parity).
- [[wikilink-scroll-to-heading]]: split out of [[wikilink-heading-targets]] (owner A3.2 (a),
  2026-12-13): a heading or block link opens its note at the top; scrolling to the heading or
  block comes later.
- [[tree-move-1c-frontmatter-links]]: split out of M1b (orchestrator, 2026-12-09, PR size). M1b
  finds frontmatter links and lists their notes in `links.skipped` without writing them; M1c
  patches them in place (owner Q2 = B). Blocks M2. Shipped in #233.
- [[tree-move-2b-remote-e2e]]: split out of M2 (PR size): the row menu on a remote vault and for a
  `read` member in a browser, and an axe pass (the behaviour shipped in M2, pinned by vitest).
- [[tree-move-axe-audit]]: the axe pass, split out of [[tree-move-2b-remote-e2e]] (its dependency
  needs a maintainer `pnpm add`; maintainer, 2026-12-13).
- [[menus-mobile-bottom-sheet]]: the tree root "+" menu ([[tree-root-new-menu]]) ships as the same
  dropdown as the other menus; menus as a bottom sheet below 768px come later (owner, 2026-12-11).
