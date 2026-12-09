---
title: "feat(server): move and rename rewrite links vault-wide, losslessly, in one transaction"
status: in-review
priority: P1
updated: 2026-12-09
blocked_by: [tree-move-1a-guards]
---

Epic: [[epic-tree-move]] · PRD [[../../prd/PRD-047-tree-move|PRD-047]] § 6 (server) ·
ADR [[../decisions/ADR-028-link-rewrite-on-move|ADR-028]] § 1–5, § 8–9. ·
PR [#232](https://github.com/chatondearu/fluffmind/pull/232)

## Goal

A note or folder move rewrites every link the ADR-028 § 2 oracle says it must, byte for byte, all
or nothing, recoverable after a crash, in one commit.

## Scope

- `relink.rs` (pure): wikilinks and Markdown links / images / reference definitions with their
  byte spans, found where `parser.rs::scan_markdown` reads text; the oracle of ADR-028 § 2 (target
  = text before `|`, cut at the first `#` (`#H`, `#^id`; never a bare `^`), `.md` removed; path
  links must stay exact-path matches; bare names exempt while they still resolve uniquely, else
  rewritten, the collateral case included; the index rule **and** a port of the SPA's
  `resolveWikilink`; the attachment rule of ADR-026 § 2); new text by § 3; the re-parse check of
  § 4.
- **Frontmatter properties** (owner, PRD-047 Q2 = B): **split into
  [[tree-move-1c-frontmatter-links]]** (orchestrator, 2026-12-09: PR size). Here they are found
  and run through the oracle; a note holding one the move would change is not written and is
  listed in `links.skipped` (never silent).
- Fixture tables shared with `apps/web` (run by `cargo test` and `vitest`):
  `utils/fixtures/wikilink-resolution.json` (both resolvers' answers, every drift case: case, title,
  first-of-several, `#H`, `#^id`, `.md`), `attachment-resolution.json`, `link-encoding.json`.
- `vault.rs`: validate (M1a) → plan (15 s budget, 503 `too-slow`) → stage → journal → move →
  swap with rollback (500 `move-failed`); the journal, roll-forward at open and the 1-hour temp
  sweep (ADR-028 § 5).
- Answers gain `links: { notes, links, skipped }` (`skipped`: the ids, after the move, of the notes
  left as they were, for M2's toast: count and names); `changed` per rewritten note after `moved`.
- `/health` gains `relink: true`; the remote registry keeps it from its probe and `/api/vaults`
  gives `server.relink` (owner, PRD-047 Q1).

## Acceptance

- [x] Note move rewrites `[[old/n]]` → `[[new/n]]` (although the index would still find `n` by
      basename), `[[old/n|alias]]`, `[[old/n#H]]`, `[[old/n#^id]]`, `![[old/n]]`,
      `[x](../old/n.md)`, `[r]: old/n.md`, and the relative links and embeds inside the moved note.
- [x] A bare `[[n]]` that still resolves uniquely is untouched; one that becomes ambiguous (the
      moved note now shares its basename) is rewritten to a path, and so are bare links to the
      other note (collateral).
- [x] Rename `n` → `m` rewrites bare `[[n]]` → `[[m]]`; a link the SPA found by title or another
      case is rewritten when it would stop resolving (fixture cases).
- [x] Folder move rewrites links to every note and attachment inside it (`<angle>` and
      percent-encoded destinations keep their form; `#fragment`, `?query`, titles kept).
- [x] Byte-for-byte on the `lossless-corpus` (every single-quoted entry of the editor's fixture)
      plus link cases (CRLF, BOM, escaped brackets, links in fences and inline code, callouts,
      boards): each file differs from its original only in the planned target bytes; untouched
      files keep their mtime.
- [x] Frontmatter (until M1c): a note whose frontmatter property links to the moved item is listed
      in `links.skipped` and left byte for byte as it was; the move succeeds.
- [x] A non-UTF-8 note, one with a refused frontmatter, and one changed on disk between plan and
      swap are listed in `links.skipped` and left as they were; the move succeeds.
- [x] One snapshot commit holds the move and the rewrites; `git log --follow` follows the note.
- [x] Failure injected during the swap restores every file and the item's path; temps gone.
- [x] Crash recovery: a journal left in `moved` state (written by the test) is rolled forward at
      open; one before `moved` is discarded; an unreadable one is kept aside as
      `.fluffmind-move.journal.broken.tmp` (a `.tmp` name: never committed); a 2-hour-old
      `.fluffmind-x.tmp` is swept and a fresh one kept.
- [x] Budget lowered in tests → 503 `too-slow`, nothing written.
- [x] `/health` says `relink`; a remote vault in `/api/vaults` carries `server.relink`.
- [x] A 5 000-note vault move timed and written in the PR (< 3 s target); `pnpm run parity` clean
      (no parser or index answer change), `cargo fmt`, `clippy -D warnings`, `cargo test` green.

## Guard tests

- `tests/move_links.rs` (new): every Acceptance case against the real binary; the "changed between
  plan and swap" case is the `vault.rs` unit test (a test hook writes the file after the rename).
- `relink.rs` unit tests + the three fixture tables in both suites.
- The exact-path rule shown to bite once (with the index's fallback accepted as "still resolves",
  the `[[old/n]]` test fails), noted in the PR.

## Notes

- Root `AGENTS.md`: a paragraph after "Moves" (rewrite, oracle, journal, `links`, `relink`).
