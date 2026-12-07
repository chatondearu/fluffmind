---
title: "feat(core): parser, index and read API in Rust with a parity harness"
status: backlog
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r1-vault-file-api]
---

Slice R2a of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **M**). Epic: [[epic-rust-core]].

## Goal

Rust parses and indexes vaults (frontmatter, title, tags, wikilinks, note ids, content roots, file watcher) and serves note list, tree and read; a parity runner proves it matches Node.

## Acceptance

- [ ] `scripts/parity/` runner + fixture vault, run in CI; known differences listed with a reason.
- [ ] Parity clean on list, tree and read (read returns raw Markdown + metadata + resolved links, no HTML).
- [ ] An external edit to a file shows up in the next read within 1 s.
- [ ] Cold start on a generated 5 000-note vault measured and written here.
