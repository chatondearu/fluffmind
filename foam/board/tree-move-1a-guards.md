---
title: "fix(server): move/rename guards, PUT 409 gone, unknown-files delete guard, moved event"
status: backlog
priority: P1
updated: 2026-12-09
---

Epic: [[epic-tree-move]] · PRD [[../../prd/PRD-047-tree-move|PRD-047]] § 6 (server) ·
ADR [[../decisions/ADR-028-link-rewrite-on-move|ADR-028]] § 6, § 7, § 9.

## Goal

The existing move, rename and delete routes are safe before any link is rewritten: two live bugs
fixed (a dot-segment target, a moved note recreated by a stale save), the ADR-028 § 6 guards in
place, and the `moved` event the SPA needs.

## Scope

- `vault.rs` `rename_note` / `rename_folder`: refuse any source or target segment starting with
  `.` (400 `hidden`; today `rename_folder` accepts `newPath: ".git/x"`, `vault.rs` 568–575);
  source no symlink and resolving to itself, target's deepest existing folder resolving to itself;
  into-itself on segments (400 `into-itself`); collision 409 `exists`; the 5 000-entry cap (413
  `too-large`, lowered in tests).
- Case folding (ADR-028 § 6): a per-vault "folds case" flag probed at open with a `Config`
  override; collision and into-itself compare case-folded paths when set; a case-only rename of
  the same item goes through a temp name.
- `save_note`: `expectedContentHash` on a missing file → `Conflict` → `409 { reason: "gone" }`
  (today `vault.rs` 464–482 recreates the note); without a hash, unchanged.
- `delete_folder(recursive)`: `409 { reason: "unknown-files" }` when the folder holds an entry the
  app does not show (a file neither note, attachment nor folder marker; a symlink; a dot entry).
- Refusals as `{ error, reason }` on `/api` and `/core/v1`.
- `emit`: `moved` (`id`, `to`, `folder`) after a note or folder move (`deleted`/`created`/`tree`
  kept for today's listeners); `/api/events` maps it to `reason: "moved"`, `path`, `to`; a
  `remote_proxy.rs` test that RS4 relays it with `to` and the local `workspaceId`.
- `pins_moved` only after a successful move (already so; a test).

## Acceptance

- [ ] `PATCH /api/folders/a {newPath: ".git/x"}`, `{newPath: "a/.hidden"}`, a source under `.foam`
      → 400 `hidden`, nothing moved.
- [ ] Symlinked source folder, symlinked target parent → refused, nothing moved.
- [ ] `a` → `a/b` (400 `into-itself`); with the case-fold override, `A` → `a/b` too.
- [ ] Collision → 409 `exists`; with the case-fold override, `Note` vs `note` → 409 and the
      case-only rename `Note` → `note` succeeds (Linux CI); the real APFS case-only rename checked by
      hand on macOS, written in the PR.
- [ ] A folder over the cap → 413 `too-large`.
- [ ] `PUT` with a hash on a moved note → 409 `gone`, no file at the old path; `PUT` without a hash
      still creates.
- [ ] Recursive delete of a folder holding a `.txt`, a symlink or a `.git` → 409 `unknown-files`;
      notes, attachments and markers only → deleted.
- [ ] `moved` reaches `/api/events` and a relayed remote stream with `to`.
- [ ] `cargo fmt`, `clippy -D warnings`, `cargo test`, `pnpm run parity` green.

## Guard tests

- `tests/move_guards.rs` (new): every Acceptance case against the real binary, case-fold cases
  through the `Config` override.
- Each guard shown to bite once (check removed → its test fails), noted in the PR.

## Notes

- No new route: `need`, `device_route`, `proxied_route` and the route-table tests unchanged.
- Root `AGENTS.md`: refusals, the `PUT` rule, `unknown-files`, the `moved` event.
