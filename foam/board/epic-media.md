---
title: "epic: media rework (files next to notes, in the tree, embed or link, dropped like an email)"
status: done
priority: P1
updated: 2026-12-13
---

PRD: [[../../prd/PRD-048-media-rework|PRD-048]] · Plan: [[../../plans/PLAN-048-media-rework|PLAN-048]] ·
ADR: [[../decisions/ADR-029-attachments-next-to-notes|ADR-029]] (accepted; supersedes ADR-026 § 1)

## Goal

New uploads go to `<note's folder>/attachments/`; files show in the tree and move with their links;
an image drops in with no form, a PDF as a chip; embed and link modes convert; a file dropped
outside the editor never navigates away (owner requests R1–R7, 2026-12-10).

## Gate

Owner requests recorded in PRD-048 § 2 (2026-12-10). Planner assumptions A1–A6 in PRD-048 § 9 are
open to the owner's review and block no card.

## Slices, in order

Sizes: S ≤ 1 day, M 2–5 days, L 1–2 weeks.

| # | Card | Size | Blocked by | Side |
| - | ---- | ---- | ---------- | ---- |
| MR0 | [[media-0-drop-guard-quiet-image]] | S | — | editor + SPA (drop guard, no image form at rest) |
| MR1 | [[media-1-server-folder-uploads-file-moves]] | M | — | server (upload `folder=`, `PATCH /api/attachments`, relink) |
| MR2 | [[media-2-tree-files]] | L | MR1, [[tree-long-names]], [[tree-root-new-menu]] | SPA (file rows, menu, drag, "Show special folders") |
| MR3 | [[media-3-drop-and-chips]] | M | MR0, MR1 | editor + SPA (note-folder uploads, chips) |
| MR4 | [[media-4-embed-link-modes]] | L | MR3 | editor (convert, `/embed`, `/image`, `/media`) + metrics + docs |
| media-5 | [[media-5-in-app-viewer]] | M | MR2 | SPA (a file row opens `/v/<vault>/f/<path>` in the content view; maintainer request 2026-12-13) |

## Acceptance

- [x] MR0–MR4 `done` (MR0 #248, MR1 #251, MR2 #268, MR3 #263, MR4 #285; media-5 #290; board
      reconciled 2026-12-13).
- [x] PRD-048 § 10 measured and written in the PRD (MR4; PRD `shipped`).
- [x] ADR-029 `accepted` (owner requests, 2026-12-10).
- [x] Root `AGENTS.md`, `apps/web/AGENTS.md`, user guide, `CHANGELOG.md` updated (MR4).

## Deferred work

- [[remote-servers-attachment-writes]]: upload, move and delete on a remote vault (still hidden).
- [[media-6-split-pane-files]]: a media file in the right pane (split), deferred by media-5 (decision 5b).
- [[split-narrow-open-in-place]]: under 768px, Alt-click / "Open to the right" open in place (media-6
  review, 2026-12-13).
- [[inline-file-link-alt-click]]: inline `[[file]]` / `[x](file)` links act like file chips (media-6
  review, 2026-12-13).
- [[editor-blocks-sfc-tests]]: Vue SFC tests for `packages/editor-blocks` (MR0's component behaviour is
  only checked by Playwright).
