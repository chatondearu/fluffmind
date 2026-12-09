---
title: "feat(server): attachment upload and delete (streamed 25 MiB cap, name sanitizer, octet-stream CSRF rule, tree cap)"
status: in-review
priority: P1
updated: 2026-12-09
blocked_by: [attachments-1a-serve-list]
---

Epic: [[epic-attachments]] · PRD [[../../prd/PRD-046-attachments|PRD-046]] § 6, § 9 ·
ADR [[../decisions/ADR-026-vault-attachments|ADR-026]] § 1, 3, 4, 6, 7, 8. Server only; the SPA
gets one URL helper (`attachmentApi` in `composables/useVaultRoute.ts`), the hook A2/A3's upload,
image and delete button call.

## Goal

A writer uploads an image or PDF into `attachments/` without being able to write elsewhere,
overwrite a file, exhaust memory, bypass the CSRF rule, or push a GitHub vault over its tree cap.

## Scope

- Folder: `attachments/` at the vault root, or inside the first content root when `content_roots`
  is set (owner, PRD-046 Q1, 2026-12-09). Created on first upload (`create_dir`, never
  through a symlink; a symlinked `attachments/` → 409).
- `DELETE /api/attachments/{*path}?vault=<v>` (`write`; owner, PRD-046 Q5, 2026-12-09): an
  attachment of the index (any folder), inside the content roots, its folder resolving to itself, a
  regular file (a symlink is never removed) → `{ path, deleted: true }` and the same event as an
  upload; anything else 404 (400 for a malformed path). JSON body like every write (`{}`).
- Owner answers that need no code: no EXIF stripping (Q6, files byte for byte), no quota or rate
  limit (Q7), no MCP tool (Q3).
- `POST /api/attachments?vault=<v>&name=<original name>` (`write`), in order:
  1. only `Content-Type: application/octet-stream`; `Sec-Fetch-Site: cross-site` → 403;
  2. extension not in the allowlist → 415; `Content-Length` > 26 214 400 → 413; both before reading;
  3. GitHub vault (an entry with `remote`): tracked size + new file > `MAX_TREE_BYTES`, or tracked
     files + 1 > `MAX_TREE_FILES` → `507 { reason: "tree-limit" }` (checked on `Content-Length`
     when present, and again after streaming). Tracked = `git ls-tree -r -l HEAD` summed, cached per
     vault, plus the files uploaded since the last snapshot commit; the cache is dropped after each
     commit;
  4. stream to `.fluffmind-<pid>-<seq>.tmp` in the folder, counting bytes (> cap → 413), 30 s idle
     → 408, the temp file removed on every failure and on a dropped connection (drop guard); magic
     bytes checked on the first bytes with A1a's sniffer (mismatch → 415); empty body → 400;
  5. under `write_lock`: `create_new` on `name`, `name-1`, … `name-999` (then 409), rename the temp
     file onto it;
  6. answer `201 { path, name, size, type }`; `state.emit(vault, "attachment", Some(path))`.
- Name sanitizer (pure function + unit tests): PRD-046 § 6 "File names".
- Gate: `POST /api/attachments` in `need`'s `ui` list (`Ui(Write)`); the CSRF rule (`is_json` check)
  accepts `application/octet-stream` on this route only. The route opts out of `DefaultBodyLimit`
  (`BODY_LIMIT` stays 16 MiB for every other route).
- Snapshot: `status --porcelain` **and** `add -A` both take the pathspec
  `':(exclude,glob)**/.fluffmind-*.tmp'`, so a streaming temp file never makes a vault look dirty
  (an empty `commit` would exit 1) nor gets committed.
- If RS3 is done when this card starts: add the upload to its allowlist per ADR-026 § 8 (streamed,
  25 MiB cap). *RS3 ([[remote-servers-3-proxy]], merged during this card's review) relays
  `/api/attachments[/…]` read-only: an upload or delete on a remote vault answers 405 (test in
  `tests/remote_proxy.rs`); relaying them is on [[remote-servers-6-offline-edits-e2e]].*

## Acceptance

- [x] Upload works in open, solo-locked and team mode; a `read` member gets 403.
- [x] Delete works for a writer; a `read` member gets 403 (PRD-046 Q5).
- [x] A snapshot after an upload commits the file (test with `git = "commit"`).
- [x] `tests/solo_lock.rs` and `tests/team_mode.rs` list the routes (route-table rows).
- [x] Clippy, fmt, `cargo test`, `pnpm run parity` clean.

PR: https://github.com/chatondearu/fluffmind/pull/220

Tests: `crates/fluffmind-server/tests/attachment_upload.rs` (names, symlinks, types, sizes, CSRF,
collisions, content roots, interrupted and stalled uploads, delete, note ops), the snapshot case in
`tests/snapshot.rs`, the tree cap in `tests/github_vault.rs`, access rows in `solo_lock.rs` and
`team_mode.rs`, the sanitizer's unit tests in `src/attachments.rs`.

## Guard tests

- **Traversal:** `name=../x.png`, `a/b.png`, `..\x.png`, `%2e%2e%2fx.png` → a sanitized name inside
  `attachments/`, nothing written elsewhere.
- **Symlinks:** `attachments` symlinked outside the vault → 409, nothing written outside.
- **Type:** an HTML body named `photo.png` → 415, no file, no temp; a PDF body named `.png` → 415.
- **Size:** chunked body of 25 MiB + 1 → 413, no file and no temp left; `Content-Length: 30000000`
  → 413 before reading; exactly 25 MiB → 201; a dropped connection mid-stream → temp removed.
- **Tree cap:** a GitHub vault whose tracked size is `MAX_TREE_BYTES` − 1 KiB (cap lowered in the
  test) → an upload of 2 KiB answers 507 `tree-limit`, nothing written; after a commit the cache is
  refreshed; a non-GitHub vault is not checked.
- **CSRF:** `multipart/form-data`, `text/plain`, `application/x-www-form-urlencoded`, no
  Content-Type → 415; `application/octet-stream` on any other write route → 415;
  `Sec-Fetch-Site: cross-site` → 403.
- **Collisions:** two uploads of `photo.png` → `photo.png`, `photo-1.png`; a pre-created `photo.png`
  is never overwritten; 1000 taken names → 409.
- **Names:** `CON.png` → `CON-file.png`; `.env.png` → `env.png`; `a‮b.png` → no bidi char;
  decomposed `é` → NFC; 300-character name → stem 80; `   .png` → `file.png`; `photo.PNG` →
  `photo.png`; `Contract (final).pdf` → `Contract-final.pdf`.
- **Snapshot:** a snapshot while an upload streams reports nothing to commit (no exit 1) and never
  commits the temp file.
- **Access:** locked, no session → 401; team non-member → 403; agent token → 401; device bearer
  (RS1, if merged) → 201 with a `write` grant, 403 with `read`.
- **Note ops:** renaming and deleting a note that embeds an attachment leaves the file in place.
- **Delete:** a writer removes an upload and a hand-placed attachment in another folder; a second
  delete, a note, a hidden file, a folder, `../x.png` → 404/400; a symlinked attachment or one under
  a symlinked folder → 404, the link and its target untouched; `read` member and agent token refused.
