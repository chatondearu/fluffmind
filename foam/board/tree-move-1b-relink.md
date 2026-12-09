---
title: "feat(server): move and rename rewrite links vault-wide, losslessly, in one transaction"
status: backlog
priority: P1
updated: 2026-12-09
blocked_by: [tree-move-1a-guards]
---

Epic: [[epic-tree-move]] · PRD [[../../prd/PRD-047-tree-move|PRD-047]] § 6 (server) ·
ADR [[../decisions/ADR-028-link-rewrite-on-move|ADR-028]] § 1–5, § 8–9.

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
- **Frontmatter properties** (owner, PRD-047 Q2 = B): string scalars at any depth, list items
  included, never keys; wikilinks inside a value, or a value that is a relative `.md` /
  attachment path. Located by the YAML parser's marks in the block as written (`parser.rs`, next
  to `patch_yaml_block`), patched in place in the scalar's own style (plain only if it reads back
  the same, single-quoted, double-quoted, literal `|`); folded `>` or a text the style cannot hold
  → `skipped`. Checked by re-parsing: the frontmatter value equals the old one with only the
  planned strings changed.
- Fixture tables shared with `apps/web` (run by `cargo test` and `vitest`):
  `utils/fixtures/wikilink-resolution.json` (both resolvers' answers, every drift case: case, title,
  first-of-several, `#H`, `#^id`, `.md`), `attachment-resolution.json`, `link-encoding.json`; and
  `crates/fluffmind-server/tests/fixtures/frontmatter-links/` (Rust only: input note, move, expected
  bytes) for the frontmatter cases.
- `vault.rs`: validate (M1a) → plan (15 s budget, 503 `too-slow`) → stage → journal → move →
  swap with rollback (500 `move-failed`); the journal, roll-forward at open and the 1-hour temp
  sweep (ADR-028 § 5).
- Answers gain `links: { notes, links, skipped }`; `changed` per rewritten note after `moved`.
- `/health` gains `relink: true`; the remote registry keeps it from its probe and `/api/vaults`
  gives `server.relink` (owner, PRD-047 Q1).

## Acceptance

- [ ] Note move rewrites `[[old/n]]` → `[[new/n]]` (although the index would still find `n` by
      basename), `[[old/n|alias]]`, `[[old/n#H]]`, `[[old/n#^id]]`, `![[old/n]]`,
      `[x](../old/n.md)`, `[r]: old/n.md`, and the relative links and embeds inside the moved note.
- [ ] A bare `[[n]]` that still resolves uniquely is untouched; one that becomes ambiguous (the
      moved note now shares its basename) is rewritten to a path, and so are bare links to the
      other note (collateral).
- [ ] Rename `n` → `m` rewrites bare `[[n]]` → `[[m]]`; a link the SPA found by title or another
      case is rewritten when it would stop resolving (fixture cases).
- [ ] Folder move rewrites links to every note and attachment inside it (`<angle>` and
      percent-encoded destinations keep their form; `#fragment`, `?query`, titles kept).
- [ ] Byte-for-byte on the 22-note `lossless-corpus` plus link cases (CRLF, BOM, escaped brackets,
      links in fences and inline code, callouts, boards): each file differs from its original only
      in the planned target bytes; untouched files keep their mtime.
- [ ] Frontmatter: `up: "[[old/n]]"`, `up: '[[old/n]]'`, `related:` block list and flow list
      items, a nested map's value, `cover: ../attachments/a.png` and a literal block holding a
      wikilink are rewritten; keys, comments (inline and full-line), quoting, indentation, key order
      and every other line keep their bytes; a key named like a link is never touched; a folded
      `>` value and a plain value whose new text would need quoting are listed in `skipped`.
- [ ] A non-UTF-8 note, one with a refused frontmatter, and one changed on disk between plan and
      swap are listed in `links.skipped` and left as they were; the move succeeds.
- [ ] One snapshot commit holds the move and the rewrites; `git log --follow` follows the note.
- [ ] Failure injected during the swap restores every file and the item's path; temps gone.
- [ ] Crash recovery: a journal left in `moved` state (written by the test) is rolled forward at
      open; one before `moved` is discarded; an unreadable one is renamed `.broken`; a 2-hour-old
      `.fluffmind-x.tmp` is swept and a fresh one kept.
- [ ] Budget lowered in tests → 503 `too-slow`, nothing written.
- [ ] `/health` says `relink`; a remote vault in `/api/vaults` carries `server.relink`.
- [ ] A 5 000-note vault move timed and written in the PR (< 3 s target); `pnpm run parity` clean
      (no parser or index answer change), `cargo fmt`, `clippy -D warnings`, `cargo test` green.

## Guard tests

- `tests/move_links.rs` (new): every Acceptance case against the real binary.
- `relink.rs` unit tests + the three fixture tables in both suites + the frontmatter fixtures.
- The exact-path rule shown to bite once (with the index's fallback accepted as "still resolves",
  the `[[old/n]]` test fails), noted in the PR.
- The frontmatter patch shown to bite once (a whole-block rewrite instead of the scalar splice →
  the comment and quoting fixture fails), noted in the PR.

## Notes

- Size: still L, at its upper end (about 2 weeks) with the frontmatter patch (Q2 = B, roughly
  +2–3 days). If it runs over, split the frontmatter part into its own card after the body
  rewrite ships, never ship a body rewrite that silently skips frontmatter links.

- Root `AGENTS.md`: a paragraph after "Attachments" (rewrite, oracle, journal, `links`, `relink`).
