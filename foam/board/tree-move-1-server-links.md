---
title: "feat(server): move and rename rewrite links vault-wide, losslessly, in one commit"
status: backlog
priority: P1
updated: 2026-12-09
---

Epic: [[epic-tree-move]] · PRD [[../../prd/PRD-047-tree-move|PRD-047]] § 6 (server) ·
ADR [[../decisions/ADR-028-link-rewrite-on-move|ADR-028]].

## Goal

`PATCH /api/notes/{id}` and `PATCH /api/folders/{path}` (and their `/core/v1` twins) move the item
and rewrite every link that pointed to it, by ADR-028, all or nothing, with the guards of § 6.

## Scope

- `relink.rs` (pure): wikilinks and Markdown links/images/reference definitions with their byte
  spans, found where `parser.rs::scan_markdown` reads text (never code, inline code, image alt,
  HTML, frontmatter); the invariant of ADR-028 § 2 (resolve before and after with the index's
  note rule and a Rust port of ADR-026 § 2's attachment rule); new text by § 3; the re-parse
  check of § 4. Shared JSON fixture tables with `apps/web` (attachment resolution, link path
  encoding), run by `cargo test` and `vitest`.
- `vault.rs`: `rename_note` / `rename_folder` run validate → plan (15 s budget) → stage → move →
  swap under `write_lock` (ADR-028 § 5), rollback on failure; the guards of § 6 (dot segments,
  symlinks, into-itself on canonical paths, collision incl. case variants, case-only rename,
  5 000-entry cap); `delete_folder(recursive)` refuses `unknown-files`; `save_note` with an
  expected hash on a missing file → `Conflict` `gone`.
- `api.rs` / `server.rs`: answers gain `links: { notes, links, skipped }`; refusals
  `{ error, reason }`; `emit` gains `moved` (`id`, `to`, `folder`) then `changed` per rewritten
  note; `/api/events` maps `moved` → `reason: "moved"`, `path`, `to`; `pins_moved` after success
  only.
- Remote: no proxy change (the routes are `Need::Ui`, relayed by RS3); a test that RS4 relays
  `moved` with `to` and the local `workspaceId`.

## Acceptance

- [ ] Moving a note to another folder rewrites `[[old/path]]`, `[[old/path|alias]]`,
      `[[old/path#h]]`, `![[old/path]]`, `[x](../old/path.md)`, `[r]: old/path.md` in other notes,
      and the relative links and embeds inside the moved note; a bare `[[name]]` that still
      resolves is untouched.
- [ ] Moving a folder rewrites links to every note and attachment inside it (PDF and image embeds,
      `<angle>` and percent-encoded destinations keep their form, `#fragment` and titles kept).
- [ ] A rename that makes a bare link ambiguous rewrites it to the other note's full path
      (collateral case).
- [ ] Byte-for-byte: on the 22-note `lossless-corpus` (+ link cases: CRLF, BOM, escaped brackets,
      links in code fences and inline code, callouts, boards), every file differs from its original
      only in the planned target bytes; untouched files are not rewritten (mtime unchanged).
- [ ] A file that cannot be rewritten (not UTF-8, refused frontmatter, failed check) is left as
      is and listed in `links.skipped`; the move succeeds.
- [ ] One snapshot commit holds the move and the rewrites (`git = "commit"` vault), and
      `git log --follow` follows the moved note.
- [ ] Refusals: `exists` (409, incl. `Note.md` vs `note.md` on a case-insensitive FS), case-only
      rename succeeds, `into-itself` (400, also `A` → `a/b`), `hidden` (400, `.git/x`, `.foam`),
      symlinked source or target folder (409/400 as `open_attachment`), outside content roots
      (400), `too-large` (413, cap lowered in tests like `Config::tree_caps`), `too-slow` (503,
      budget lowered in tests), recursive delete of a folder with an unknown file (409
      `unknown-files`), `PUT` with a hash on a moved note (409 `gone`), `PUT` without hash still
      creates.
- [ ] Failure injected during the swap (a read-only target file in tests) restores every file and
      the item's old path; temps are gone.
- [ ] Team mode: a `read` member gets 403 on the PATCH routes (rows in `tests/team_mode.rs`).
- [ ] `pnpm run parity` clean (no parser or index answer changes), `cargo fmt`, `clippy -D warnings`,
      `cargo test` green; a 5 000-note vault move timed and written in the PR (< 3 s target).

## Guard tests

- `tests/move_links.rs` (new): every Acceptance case above against the real binary.
- `relink.rs` unit tests + the shared fixture tables (also run by `apps/web` vitest).
- Each guard is shown to bite once by hand (remove the check → its test fails), noted in the PR.

## Notes

- No new route: `need`, `device_route`, `proxied_route` and the route-table tests stay as they are;
  only `team_mode.rs` gains PATCH rows if missing.
- Root `AGENTS.md`: a paragraph after "Attachments" (move routes, rewrite, refusals, `PUT` rule,
  `moved` event).
