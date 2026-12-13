---
title: "fix(server): a changed frontmatter key keeps its inline comment and list style"
status: review
priority: P2
updated: 2026-12-13
blocked_by: []
---

Epic: [[epic-templates]] § Deferred work · PRD [[../../prd/PRD-049-templates|PRD-049]] D11, D17.
Size S–M. Split out of [[note-frontmatter-source-fidelity]] (owner, B3.3 (a), 2026-12-13).
Release: 2.0.0-beta.7.

## Problem

A blocks-mode save keeps unchanged keys byte for byte (`parser.rs` `patch_note_file`,
`patch_yaml_block`), but a **changed** key is rendered anew (`yaml_node`): its trailing inline
comment (`status: draft # review Friday`) goes, and a flow list (`tags: [a, b]`) comes back as a
block list. Comment lines between keys already survive.

## Goal

A changed key keeps its trailing comment and the flow or block style of the sequence it replaces.

## Scope

- `patch_yaml_block`: keep the key's trailing `# …` comment; when the old value was a flow
  sequence (`[…]`) and the new one is a sequence of scalars, write it flow; a block sequence stays
  block (its indentation kept). Other value kinds render as today.
- The re-parse check stays: the patched block must parse back to the saved object.

## Acceptance

- [x] Changing a commented key keeps its comment; changing a flow list keeps it flow; a block list
      stays block with its indentation.
- [x] Unit tests next to `a_save_keeps_the_frontmatter_as_written`; a case in
      `e2e/parity/frontmatter-save.spec.ts` (app target); `cargo fmt`, `clippy -D warnings`,
      `cargo test`, `pnpm run parity` green.

## Overlaps

`parser.rs` with [[note-property-date-display]] and [[ui-redesign-inline-tags]] (other
functions: rebase); `frontmatter-save.spec.ts` with [[note-frontmatter-source-fidelity]].
