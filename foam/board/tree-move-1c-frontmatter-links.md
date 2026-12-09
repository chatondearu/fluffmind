---
title: "feat(server): a move rewrites links in frontmatter properties, patched in place"
status: in-review
priority: P1
updated: 2026-12-09
blocked_by: [tree-move-1b-relink]
---

Epic: [[epic-tree-move]] · PRD [[../../prd/PRD-047-tree-move|PRD-047]] § 6 and § 9 (owner decision
Q2 = B, 2026-12-09) · ADR [[../decisions/ADR-028-link-rewrite-on-move|ADR-028]] § 2–4. Split out of
[[tree-move-1b-relink]] (orchestrator, 2026-12-09) to keep that PR reviewable. Blocks
[[tree-move-2-context-menu]]: no UI move ships while frontmatter links are only reported.
PR: [#233](https://github.com/chatondearu/fluffmind/pull/233) (also: `links.skipped` gives
`{ id, reason }`).

## Goal

A move rewrites the links held in frontmatter properties the way M1b rewrites body links: only the
link text inside the scalar changes, every other byte of the block stays.

## Today (M1b)

`relink.rs::Relink::frontmatter_links` finds them (string values at any depth, never keys: a
wikilink inside a value, or a value that is a relative `.md` / attachment path), runs the same
oracle, and when one would change, the note is **not written at all** (its body links included)
and listed in `links.skipped` (`tests/move_links.rs`
`notes_it_cannot_rewrite_are_listed_and_left_as_they_were`). Never silent, never rewritten.

## Scope

- Locate each scalar in the block as written: yaml-rust2 0.13 gives a scalar's start mark only, so
  an end scanner per style (plain, single-quoted, double-quoted, literal `|`), next to
  `parser.rs::patch_yaml_block`.
- Patch in place in the scalar's own style: plain only if it reads back the same (no `: `, ` #`,
  leading indicator), single-quoted (`'` doubled), double-quoted (`"` and `\` escaped), literal
  block (raw). Folded `>` or a text the style cannot hold → the note stays in `skipped`.
- A path value keeps a path value (no percent-encoding: YAML is not a URL).
- Check by re-parsing: the frontmatter value equals the old one with only the planned strings
  changed; the body check of M1b unchanged.
- Fixtures: `crates/fluffmind-server/tests/fixtures/frontmatter-links/` (input note, move,
  expected bytes).

## Acceptance

- [x] `up: "[[old/n]]"`, `up: '[[old/n]]'`, `related:` block list and flow list items, a nested
      map's value, `cover: ../attachments/a.png` and a literal block holding a wikilink are
      rewritten; keys, comments (inline and full-line), quoting, indentation, key order and every
      other line keep their bytes; a key named like a link is never touched; a folded `>` value
      and a plain value whose new text would need quoting are listed in `skipped`.
- [x] Body and frontmatter links of one note are rewritten together (one file write).
- [x] The frontmatter patch shown to bite once (a whole-block rewrite instead of the scalar splice
      → the comment and quoting fixture fails), noted in the PR.
- [x] `pnpm run parity` clean, `cargo fmt`, `clippy -D warnings`, `cargo test` green.
- [x] Root `AGENTS.md` link-rewrite paragraph: drop the "reported, not rewritten" shortcut.
