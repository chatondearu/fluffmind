---
title: "feat(server): serve and list vault attachments (index, path and type guards, safe headers)"
status: in-review
priority: P1
updated: 2026-12-09
---

Epic: [[epic-attachments]] · PRD [[../../prd/PRD-046-attachments|PRD-046]] § 6 ·
ADR [[../decisions/ADR-026-vault-attachments|ADR-026]] § 3, 5, 8, 9. Server only, read side: no
upload (that is [[attachments-1b-upload]]), no SPA change.

## Goal

Anyone who can read a vault gets its allowed-type files (images, PDFs) with headers that never let
the browser run one as a page, and nothing outside the vault's readable area is ever answered.

## Scope

- Index: `walk` / `refresh` also record allowed-type files (png, jpg, jpeg, gif, webp, avif, svg,
  pdf) with their size: same `IGNORED_DIRS`, content roots and no-symlink rule as notes, plus no path
  segment starting with `.`. `GET /api/notes`, graph, search and backlinks unchanged.
- `GET /api/attachments?vault=<v>` (`read`): `{ attachments: [{ path, size }], truncated }`, at
  most 20 000, sorted by path, from the index.
- `GET|HEAD /api/attachments/{*path}?vault=<v>` (`read`): `join_relative`, no segment starting with
  `.`, inside content roots, extension in the allowlist, canonical parent inside the vault; then
  **one handle**: open the final path without following a symlink (`O_NOFOLLOW`; Windows: open as a
  reparse point and refuse it), `fstat` it is a regular file, sniff the first bytes **from that
  handle**, stream the rest from it (no check-then-open gap like `vault.rs` `contained`).
- Sniffer (pure function + unit tests): PNG, JPEG, GIF, WebP (`RIFF….WEBP`), AVIF (`ftyp` brand
  `avif`/`avis`), PDF (`%PDF-`); SVG = optional UTF-8 BOM, whitespace, then `<?xml`, `<!--`,
  `<!DOCTYPE svg` or `<svg`, and the root element is `svg` (an `<html` / XHTML root or an XHTML
  namespace on the root → refused). Extension and sniffed type must agree, else 415.
- Headers (ADR-026 § 5): `Content-Type` = sniffed type, `X-Content-Type-Options: nosniff`,
  `Content-Disposition: inline; filename="<ascii>"; filename*=UTF-8''<pct>`,
  `Cross-Origin-Resource-Policy: same-origin`, `Cache-Control: private, no-cache`, `ETag` (size +
  mtime) and 304 on `If-None-Match`. CSP: `default-src 'none'; style-src 'unsafe-inline';
  frame-ancestors 'self'; sandbox` for every type **except PDF**, which gets
  `default-src 'none'; frame-ancestors 'self'` (no `sandbox`: it breaks the browsers' PDF viewers).
- Gate: both routes in `need`'s `ui` list (`Ui(Read)`).
- If RS3 is done when this card starts: add the GET routes to its allowlist per ADR-026 § 8 (local
  security headers on the answer).

## Acceptance

- [x] Serve and list work in open, solo-locked and team mode (`read` member included).
- [x] `tests/solo_lock.rs` and `tests/team_mode.rs` list both routes (route-table rows).
- [x] Clippy, fmt, `cargo test`, `pnpm run parity` clean (no `expected.json` change).

PR: https://github.com/chatondearu/fluffmind/pull/213

RS3 (the proxy, #216) lands after this card and adds `/api/attachments` to its allowlist
(ADR-026 § 8). Guard tests: `crates/fluffmind-server/tests/attachments.rs`, the access rows in
`solo_lock.rs` and `team_mode.rs`, the sniffer's unit tests in `src/attachments.rs`.

## Follow-ups (review of #213, no code in this card)

- After the open, check the handle's real path (`F_GETPATH` on macOS, `/proc/self/fd/<n>` on
  Linux, `GetFinalPathNameByHandle` on Windows) is inside the canonical vault root, closing the
  gap between `real_parent` and the open when a parent folder is swapped for a symlink.
- The Windows branch of `vault.rs` `open_no_follow` was never compiled: add a
  `cargo check --target x86_64-pc-windows-msvc` step to CI.

## Guard tests

- **Traversal:** `../x.png`, `%2e%2e/x.png`, `a//b.png`, `/etc/passwd`, `C:x.png`, `\`, NUL → 400/404.
- **Hidden paths:** `.git/config`, `.obsidian/x.png`, `a/.hidden.png`, `.fluffmind-1-2.tmp` → 404.
- **Symlinks:** `attachments/x.png` → `/etc/hosts`, → a vault image, a symlinked folder on the path,
  a symlinked `attachments/` → 404; a file outside content roots → 404.
- **Type:** an HTML file named `photo.png` → 415; a PDF named `.png` → 415; `x.exe`, `x.html`,
  `x.md`, `x.svgz` → 404/415; an XHTML document named `x.svg` → 415; SVGs with a BOM, leading
  whitespace, an XML prolog, a comment and `<!DOCTYPE svg …>` → served as `image/svg+xml`.
- **Headers:** every 200 has `nosniff`, `Content-Disposition: inline`, CORP `same-origin` and a CSP
  with `default-src 'none'`; **every SVG response** (each SVG fixture above, plus one with
  `<script>`) has `sandbox` in its CSP; a PDF response has no `sandbox`; `Content-Type` never comes
  from the request.
- **Access:** no session (locked) → 401; team non-member → 403; agent token → 401 (not a credential
  on UI routes); device bearer (RS1, if merged) → 200 with a `read` grant.
- **Index:** a file added, renamed or deleted by hand shows up in / leaves the list after the
  watcher event; `scripts/parity/fixture/attachments/readme.txt` stays out of every answer.
