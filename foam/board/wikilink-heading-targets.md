---
title: "fix(server): wikilinks with #heading or #^block resolve in the index"
status: backlog
priority: P2
updated: 2026-12-09
---

Found while planning [[epic-tree-move]] (ADR-028 § 2, orchestrator review of #230).

## Goal

`[[note#Heading]]` and `[[note#^block]]` count as links to `note` for backlinks, the graph and
search, as in Obsidian and Foam.

## Why

`parser.rs::extract_wikilinks` (670–700) keeps `#Heading` in the target, so the index's
`Resolver` looks for a note named `note#Heading` and never finds it. ADR-028's oracle cuts at `#`
for the rewrite only, because the parity suite pins the index's answers.

## Acceptance

- [ ] The target is cut at the first `#` (never at a bare `^`); the alias and the cut part kept
      for display.
- [ ] Parity: new fixture notes, `node scripts/parity/run.mjs --update` reviewed by hand, the
      difference with the recorded Node answers listed with its reason in
      `scripts/parity/README.md`.
- [ ] Backlinks and graph include such links (`tests/front_door.rs`).
