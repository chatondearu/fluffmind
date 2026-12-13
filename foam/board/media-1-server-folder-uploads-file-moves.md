---
title: "feat(server): uploads into the note's folder attachments/, move or rename one attachment with its links"
status: done
priority: P1
updated: 2026-12-13
github_issue: 246
---

Shipped: PR #251 (merged 2026-12-10; root `AGENTS.md` in the same PR, commit `8ab39a6`). Board
status reconciled on 2026-12-13.

Epic: [[epic-media]] · PRD [[../../prd/PRD-048-media-rework|PRD-048]] § 6 (server) ·
ADR [[../decisions/ADR-029-attachments-next-to-notes|ADR-029]] § 1–3 · Plan
[[../../plans/PLAN-048-media-rework|PLAN-048]] (MR1).

## Goal

The binary stores an upload in `<folder>/attachments/` when the SPA names the note's folder, and
moves or renames a single attachment through ADR-028's job so every link to it follows.

## Scope

- `POST /api/attachments?vault=&name=&folder=`: `folder` vault-relative (empty = the vault root,
  the first content root with `content_roots`); target `<folder>/attachments/`, created when
  missing. Guards: `join_relative`, a dot segment → 400 `hidden`, outside the content roots → the
  same refusal as a note write there, a symlinked component (the folder or `attachments/`) → 409
  `symlink`, everything else as A1b (temp file, cap, sniff, `create_new`, tree cap, event).
  Without `folder`: today's target (compat).
- `PATCH /api/attachments/{*path}` `{ newPath }`, `Need::Ui(Write)`, JSON: the source must be an
  indexed attachment (404 otherwise), the target an allowed type with the **same extension**
  (case-insensitive; else 400 `extension`). Runs `vault.rs::Job` with the file as the moved item:
  plan with the attachment resolvers (`relink.rs`, the `resolveAttachment` port), stage, journal,
  `rename_noreplace`, swaps, recovery, one snapshot; refusals `hidden`, `symlink`, `exists`,
  `too-slow`, `move-failed` as ADR-028 § 6. Answer `{ path, links: { notes, links, skipped } }`;
  events `moved` (`id` = old path, `to`, `folder: false`) then `attachment` (path = new path), so
  `/api/events` gives `reason: "moved"` then `reason: "attachment"`.
- `server.rs::need` class, rows in `tests/solo_lock.rs` and `tests/team_mode.rs` (and the device
  rows); `remote::proxied_route`: the new route on a remote vault answers 405 like upload and
  delete.
- `/core/v1`: not added (attachments are not on `/core/v1` today).
- Root `AGENTS.md`: the attachments paragraph (A1b) gets `folder=` and the move route.

## Acceptance

- [ ] Upload with `folder=projects` writes `projects/attachments/<name>`; `folder=` empty or absent
      keeps `attachments/` (first content root with roots); `folder=.git`, `folder=../x`, a folder
      outside the roots and a symlinked `projects/attachments` are refused with their reasons.
- [ ] Moving `projects/attachments/a.png` to `archive/attachments/a.png` rewrites `![](attachments/a.png)`
      in `projects/plan.md` to `![](../archive/attachments/a.png)`, `[[a.png]]` stays (unique bare
      name), one snapshot commit holds both; renaming to `b.jpg` is 400 `extension`; a taken target
      409 `exists`.
- [ ] A `read` member gets 403; a remote vault's call 405; `cargo fmt`, `clippy -D warnings`,
      `cargo test`, `pnpm run parity` green.

## Guard tests

- `tests/attachment_upload.rs`: folder target, each folder refusal, symlinked folder, compat
  without `folder`.
- `tests/move_links.rs`: single-attachment move (Markdown, wikilink with path, bare name made
  ambiguous, frontmatter value), `extension`, `exists`, journal recovery of a file move.
- Route rows: `solo_lock.rs`, `team_mode.rs`, `remote_proxy.rs`.
