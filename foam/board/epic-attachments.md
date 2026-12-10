---
title: "epic: images and PDFs in notes (attachments)"
status: in-review
priority: P1
updated: 2026-12-09
---

PRD: [[../../prd/PRD-046-attachments|PRD-046]] · ADR: [[../decisions/ADR-026-vault-attachments|ADR-026]] (accepted)

## Goal

Like Notion / Obsidian: upload images and PDFs into a vault's `attachments/` folder by paste, drop or
a button, show them inside pages (standard Markdown and Obsidian `![[…]]`), preview PDFs with the
browser's viewer, and open linked files — behind the same gate as notes (owner M1a, M2a, M3, M4a,
M5, 2026-12-08).

## Gate

Owner decisions recorded in PRD-046 § 2 (2026-12-08). PRD-046 § 9 Q1–Q7 were answered by the owner
on 2026-12-09: `attachments/` in the first content root (Q1), no link rewrite on move (Q2), no MCP
tool (Q3), remote images kept (Q4), writers may delete an attachment (Q5: route in A1b, button in A2
and A3), files byte for byte with metadata kept (Q6, said in A4's user docs), no quota (Q7). Nothing
is pending.

## Slices, in order

Sizes: S ≤ 1 day, M 2–5 days, L 1–2 weeks. One slice in progress at a time.

| # | Card | Size | Blocked by | Side |
| - | ---- | ---- | ---------- | ---- |
| A1a | [[attachments-1a-serve-list]] | M | — | server (index, serve, list, headers) |
| A1b | [[attachments-1b-upload]] | M | A1a | server (upload, delete, CSRF exception, snapshot, tree cap) |
| A2 | [[attachments-2-editor-upload-images]] | M | A1b | editor + SPA |
| A3 | [[attachments-3-pdf-links-picker]] | M | A2 | editor + SPA (+ PDF CSP check) |
| A4 | [[attachments-4-e2e-docs]] | S | A3 | e2e + docs |

Independent of the remote-servers epic: whichever of A1a/A1b and RS3 ships second carries
ADR-026 § 8 (proxy allowlist line; a line is already on [[remote-servers-3-proxy]]).

## Acceptance

- [ ] A1a, A1b, A2–A4 `done` (A1a–A3 merged, A4 in review; the cards close on the owner's review).
- [x] PRD-046 success metrics checked and written in the PRD (§ 10, measured by A4; PRD `shipped`).
- [x] ADR-026 `accepted` (owner decisions 2026-12-08).
- [x] AGENTS.md describes the attachment routes, the upload content type and the served-file headers
      (root A1a/A1b paragraphs, `apps/web/AGENTS.md` § Note page; user guide
      `apps/docs/guide/attachments.md`).

## Deferred work

- [[remote-servers-attachment-writes]]: attachment upload and delete on a remote server's vault
  (relayed read-only; A2 hides the controls there).

## Review against what shipped (planner, 2026-12-10)

A1a–A4 are merged (#213, #220, #224, #226, #227); the cards stay `in-review` until the owner's
review (A3's manual PDF-viewer check is still open). The owner found the result "unfinished"; the
gaps, all carried by [[epic-media]] (PRD-048, ADR-029, which supersedes ADR-026 § 1):

- the image block shows its URL, alt and decorative fields to every writer at rest → [[media-0-drop-guard-quiet-image]];
- every upload is an embed (a PDF always opens a large viewer), no compact file form → [[media-3-drop-and-chips]], [[media-4-embed-link-modes]];
- a file dropped outside the editor makes the browser leave the app → [[media-0-drop-guard-quiet-image]];
- files sit in one root `attachments/`, invisible in the tree → [[media-1-server-folder-uploads-file-moves]], [[media-2-tree-files]].
