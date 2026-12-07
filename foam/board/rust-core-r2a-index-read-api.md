---
title: "feat(core): parser, index and read API in Rust with a parity harness"
status: in-review
priority: P1
updated: 2026-12-07
blocked_by: [rust-core-r1-vault-file-api]
---

Slice R2a of [[../../plans/PLAN-043-rust-core|PLAN-043]] (size **M**). Epic: [[epic-rust-core]].

## Goal

Rust parses and indexes vaults (frontmatter, title, tags, wikilinks, note ids, content roots, file watcher) and serves note list, tree and read; a parity runner proves it matches Node.

## Acceptance

- [x] `scripts/parity/` runner + fixture vault, run in CI; known differences listed with a reason.
- [x] Parity clean on list, tree and read (read returns raw Markdown + metadata + resolved links, no HTML).
- [x] An external edit to a file shows up in the next read within 1 s.
- [x] Cold start on a generated 5 000-note vault measured and written here.

## Notes

- PR: https://github.com/chatondearu/fluffmind/pull/167
- Routes: `GET /core/v1/vaults/{vault}/notes` → `{ notes, folders }` (the tree's data, as Node's `GET /api/notes`) and `GET …/notes/{id}` → `{ note: { id, title, frontmatter, content }, links }`. Nothing in Node calls them yet (R2a adds no read proxy).
- Tags are frontmatter fields: they come back in `frontmatter`, as in Node.
- Parity: `pnpm parity` (CI job `parity`), whole vault and `content_roots = ["projets"]`; known differences in `scripts/parity/README.md`.
- Freshness: a `notify` watcher marks changed paths; the next list or read re-parses them (a folder change rescans). Test `external_edits_show_up_within_one_second`.
- Cold start, 5 000 generated notes (`scripts/parity/cold-start.mts`, release build, macOS laptop, 3 runs): Rust spawn → first list **138–398 ms** (first run 398, then 153 and 138); Node `buildVaultIndex` on the same vault 1.06–1.17 s.
- Folded in from the R1 review: the `Host` guard now accepts what the bind check accepts (`localhost`, `127.0.0.0/8`, `::1`); test for the 16 MB body limit (413, `{ error }`). Git-live pull with `FLUFFMIND_CORE_URL` on: core saves are not committed, so the tree is dirty and `git pull --rebase` refuses (409, no data touched); `--no-autostash` keeps a `rebase.autoStash` config from stashing those edits (test in `packages/integrations`).
- Security, outside this slice: gray-matter `eval`s a `---js` frontmatter block, so the Node index runs code from any note it parses. Rust never does (known difference 5).
- Deferred: content-root enforcement on Rust writes (Node still enforces it before forwarding); a basename map for link resolution (R2b, with backlinks).
