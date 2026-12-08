---
title: "epic: images and PDFs in notes (attachments)"
status: backlog
priority: P1
updated: 2026-12-08
---

PRD: [[../../prd/PRD-046-attachments|PRD-046]] · ADR: [[../decisions/ADR-026-vault-attachments|ADR-026]] (accepted)

## Goal

Like Notion / Obsidian: upload images and PDFs into a vault's `attachments/` folder by paste, drop or
a button, show them inside pages (standard Markdown and Obsidian `![[…]]`), preview PDFs with the
browser's viewer, and open linked files — behind the same gate as notes (owner M1a, M2a, M3, M4a,
M5, 2026-12-08).

## Gate

Owner decisions recorded in PRD-046 § 2 (2026-12-08). PRD-046 § 9 Q1–Q7 are **pending owner**,
each with a recommendation. A1a can start now (no open question touches it); A1b waits for Q1
(where `attachments/` goes with content roots) and Q7 (quota).

## Slices, in order

Sizes: S ≤ 1 day, M 2–5 days, L 1–2 weeks. One slice in progress at a time.

| # | Card | Size | Blocked by | Side |
| - | ---- | ---- | ---------- | ---- |
| A1a | [[attachments-1a-serve-list]] | M | — | server (index, serve, list, headers) |
| A1b | [[attachments-1b-upload]] | M | A1a | server (upload, CSRF exception, snapshot, tree cap) |
| A2 | [[attachments-2-editor-upload-images]] | M | A1b | editor + SPA |
| A3 | [[attachments-3-pdf-links-picker]] | M | A2 | editor + SPA (+ PDF CSP check) |
| A4 | [[attachments-4-e2e-docs]] | S | A3 | e2e + docs |

Independent of the remote-servers epic: whichever of A1a/A1b and RS3 ships second carries
ADR-026 § 8 (proxy allowlist line; a line is already on [[remote-servers-3-proxy]]).

## Acceptance

- [ ] A1a, A1b, A2–A4 `done`.
- [ ] PRD-046 success metrics checked and written in the PRD.
- [x] ADR-026 `accepted` (owner decisions 2026-12-08).
- [ ] AGENTS.md describes the attachment routes, the upload content type and the served-file headers.
