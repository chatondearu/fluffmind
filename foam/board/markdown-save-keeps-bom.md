---
title: "fix: a save keeps the file's BOM"
status: review
priority: P2
updated: 2026-12-13
---

Follow-up of [[note-frontmatter-source-fidelity]] (review of #302). Size S. Release: 2.0.0-beta.7.

## Goal

A note save never drops a UTF-8 byte order mark the file had, and never adds one it had not.

## Problem

The note read strips the BOM (`parser.rs`: `fence`, `split_frontmatter`, `frontmatter_text`), so a
save from Markdown mode (`frontmatterText`, `vault.rs` `typed_note_file`) wrote the file without it.
A Blocks save of a note without frontmatter (`serialize_note_file`) and a raw write (`/core/v1`
`PUT`, MCP / agent `write_note`) lost it too; only the frontmatter patch (`patch_note_file`) kept it.

## Fix

`vault.rs` `keep_bom`, on both write paths (`save_note`: Markdown mode, Blocks / properties, board,
`create_task`; `write_note`: `/core/v1`, MCP, agent REST): an existing file keeps its BOM state, a
leading BOM in the new text is dropped when the file had none; a new file is written as given.

## Acceptance

- [x] Markdown-mode, properties, body-only (with and without frontmatter) saves keep a BOM, CRLF
      included; a save to a file without one never adds it (`tests/front_door.rs`
      `every_save_keeps_the_files_bom_and_never_adds_one`).
- [x] A raw write (`Vault::write_note`) keeps or never adds it (`vault.rs` unit test).
- [x] `cargo fmt`, `clippy -D warnings`, `cargo test -p fluffmind-server`, `pnpm lint`,
      `typecheck`, `test`, `pnpm run parity` green.
