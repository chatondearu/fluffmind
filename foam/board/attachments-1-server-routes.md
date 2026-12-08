---
title: "feat(server): attachment upload, serve and list routes with type, size and path guards"
status: ready
priority: P1
updated: 2026-12-08
---

Epic: [[epic-attachments]] · PRD [[../../prd/PRD-046-attachments|PRD-046]] § 6 ·
ADR [[../decisions/ADR-026-vault-attachments|ADR-026]] § 1, 3–9. Server only: no SPA change.

## Goal

A vault accepts an uploaded image or PDF into `attachments/` and serves allowed-type files to
anyone who can read the vault, with no way to write outside the vault, overwrite a file, or make
the browser run a served file as a page.

## Scope

- Folder: `attachments/` at the vault root, or inside the first content root when `content_roots`
  is set (PRD-046 Q1 recommendation). Created on first upload (`create_dir`, never through a
  symlink).
- `POST /api/attachments?vault=<v>&name=<original name>` (`write`): only
  `Content-Type: application/octet-stream`; `Sec-Fetch-Site: cross-site` → 403; extension not in
  the allowlist (png, jpg, jpeg, gif, webp, avif, svg, pdf) → 415 before reading; `Content-Length`
  > 25 MiB → 413 before reading; stream to `.fluffmind-<pid>-<seq>.tmp` in the folder, counting
  bytes (> 26 214 400 → 413), 30 s idle → 408, temp removed on every failure (drop guard); magic
  bytes checked on the first bytes (mismatch → 415); empty body → 400. Then under `write_lock`:
  `create_new` on `name`, `name-1`, … `name-999` (then 409), rename the temp onto it. Answer
  `201 { path, name, size, type }`; `state.emit(vault, "attachment", Some(path))`.
- Name sanitizer (pure function + unit tests): PRD-046 § 6 "File names".
- `GET|HEAD /api/attachments/{*path}?vault=<v>` (`read`): `join_relative`, no segment starting with
  `.`, inside content roots, `contained`, final path not a symlink and a regular file, extension in
  the allowlist, magic bytes match (else 415), streamed (not buffered). Headers of ADR-026 § 5
  (`nosniff`, CSP with `sandbox`, `Content-Disposition: inline` with an RFC 6266 `filename*`,
  CORP `same-origin`, `Cache-Control: private, no-cache`, `ETag`, 304 on `If-None-Match`).
- `GET /api/attachments?vault=<v>` (`read`): `{ attachments: [{ path, size }], truncated }`, at
  most 20 000, sorted by path, from the index.
- Index: `walk` / `refresh` also record allowed-type files (same ignores, content roots, no
  symlink, no dot segment); `GET /api/notes`, graph, search and backlinks unchanged.
- Gate: the three routes in `need`'s `ui` list (`Ui(Read)` for GET/HEAD, `Ui(Write)` for POST);
  the CSRF rule accepts `application/octet-stream` on `POST /api/attachments` only. The route opts
  out of `DefaultBodyLimit` (`BODY_LIMIT` stays 16 MiB for every other route).
- Snapshot: `git add -A -- . ':(exclude,glob)**/.fluffmind-*.tmp'`.
- If RS3 is done when this card starts: add `/api/attachments[/…]` to its allowlist per ADR-026 § 8
  (streamed, 25 MiB upload cap, local security headers on the answer).

## Acceptance

- [ ] Upload, serve and list work in open, solo-locked and team mode; a `read` member is served and
      listed but gets 403 on upload.
- [ ] A snapshot after an upload commits the file (test with `git = "commit"`).
- [ ] `tests/solo_lock.rs` and `tests/team_mode.rs` list the three routes (route-table rows).
- [ ] Clippy, fmt, `cargo test`, `pnpm run parity` clean (no expected.json change).

## Guard tests

- **Traversal:** `name=../x.png`, `name=a/b.png`, `name=..\x.png`, `name=%2e%2e%2fx.png` → saved as a
  sanitized name inside `attachments/` (never elsewhere); serve `../`, `%2e%2e/`, `a//b`, `/etc/passwd`,
  `C:x`, NUL → 400/404.
- **Hidden paths:** serve `.git/config`, `.obsidian/x.png`, `a/.hidden.png`, a `.fluffmind-*.tmp` → 404.
- **Symlinks:** `attachments` symlinked outside the vault → upload 409, nothing written outside;
  `attachments/x.png` symlink to `/etc/hosts` or to a vault image → serve 404; a symlinked folder on
  the path → 404.
- **Type:** an HTML file named `photo.png` → 415 (upload and hand-placed serve); a PDF named `.png` →
  415; `x.exe`, `x.html`, `x.md`, `x.svgz` → 415; `Content-Type` of a served PNG is `image/png`
  whatever the request sent.
- **Headers:** every 200 has `nosniff`, the CSP with `default-src 'none'` and `sandbox`,
  `Content-Disposition: inline`, CORP `same-origin`; an SVG with `<script>` is served as
  `image/svg+xml` with that CSP.
- **Size:** body of 25 MiB + 1 without `Content-Length` (chunked) → 413, no file and no temp left;
  `Content-Length: 30000000` → 413 before reading; a 25 MiB file → 201; the process memory does not
  hold the body (stream test with a chunked body and a dropped connection → temp removed).
- **CSRF:** `multipart/form-data`, `text/plain`, `application/x-www-form-urlencoded`, missing
  Content-Type → 415; `application/octet-stream` on any other write route → 415;
  `Sec-Fetch-Site: cross-site` → 403.
- **Collisions:** two uploads of `photo.png` → `photo.png`, `photo-1.png`; an existing `Photo.png`
  (case-insensitive file system simulated by a pre-created name) is never overwritten; 1000 taken
  names → 409.
- **Names:** `CON.png` → `CON-file.png`; `.env.png` → `env.png`; `a‮b.png` → no bidi char;
  `é` decomposed → NFC; 300-character name → stem 80; `   .png` → `file.png`; `photo.PNG` → `photo.png`.
- **Access:** no session (locked) → 401; team non-member → 403; agent token → 403; device bearer
  (RS1, if merged) → served and uploadable with a `write` grant, 403 with `read`.
- **Snapshot:** a snapshot started while an upload streams does not commit the temp file.
- **Note ops:** renaming and deleting a note that embeds an attachment leaves the file in place.
