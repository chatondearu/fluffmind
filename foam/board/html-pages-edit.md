---
title: "feat: edit a vault HTML file with CodeMirror"
status: backlog
priority: P2
updated: 2026-12-17
github_issue: 377
blocked_by: [html-pages-view]
---

Epic: [[epic-html-pages]] · PRD [[../prd/PRD-051-html-pages-and-sharing|PRD-051]] § edit ·
ADR [[../decisions/ADR-033-html-pages-sandbox|ADR-033]] § Amends · Plan
[[../plans/PLAN-051-html-pages|PLAN-051]] § 2. Size S. Open at intake: a file with mixed line
endings (refuse to edit, or save with one ending). The 25 MiB cap counts the decoded text; the
remote relay needs the same body bound (PLAN-051 § 2).

## Goal

A writer saves a vault `.html` / `.htm` file from a CodeMirror HTML mode. That PR amends ADR-030
(H7b). A reader does not see the editor.

## Acceptance

Research § D `html-pages-edit`, with H7b instead of a textarea, and the 25 MiB cap (H8b):

- [ ] CodeMirror HTML mode, lazy chunk, not imported by `packages/editor-blocks`.
- [ ] The same PR amends [[../decisions/ADR-030-codemirror-markdown-source-view|ADR-030]]: it is
      no longer "Markdown source view only", and the ESLint exception list includes this
      component only.
- [ ] A writer saves the text. Containment matches a note write (no symlink, no dot segment,
      inside the content roots). Bytes round-trip. Over 25 MiB is refused, nothing written.
- [ ] A reader does not see the editor.
- [ ] The Markdown parser, frontmatter and wikilink rewrite do not grow an HTML mode.

## Tests to add

- [ ] Rows in `tests/solo_lock.rs` and `tests/team_mode.rs` for the save route, including the
      device-route rows (write follows the vault write role).
- [ ] A reader receives no editor (browser or route, whichever the slice uses to hide it).
- [ ] The viewer tests still hold after this PR: `parent` access throws, and the sandbox has no
      `allow-same-origin`.
