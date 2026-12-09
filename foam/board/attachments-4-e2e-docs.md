---
title: "test(e2e): attachments end to end; docs and AGENTS.md"
status: in-progress
priority: P2
updated: 2026-12-09
blocked_by: [attachments-3-pdf-links-picker]
---

Epic: [[epic-attachments]] · PRD [[../../prd/PRD-046-attachments|PRD-046]] § 10 ·
ADR [[../decisions/ADR-026-vault-attachments|ADR-026]].

## Goal

The whole flow is covered by browser tests against the real binary, and the docs say where files
go, what is allowed and how it is served.

## Scope

- Playwright specs (next to `e2e/parity/`, `app` target, same runner and CI job): paste an image
  (synthetic `ClipboardEvent` with a `File`), drop a PDF, use the button; reload; the image and the
  PDF frame render; the note file on disk has the relative lines; `read` member sees no upload
  control (team instance); an oversized file shows the error toast.
- Security smoke in the same suite: a vault SVG with `<script>` opened top-level runs nothing; a
  `.png` that is HTML is never rendered as a page (415).
- Docs: `apps/docs` user page (adding images and PDFs, `attachments/` (inside the first content
  root when the vault has content roots), allowed types, 25 MiB, Obsidian embeds, GitHub vaults
  commit files as they are, no LFS, deleting a file (writers; on a GitHub vault it stays in the
  repository's history), and that **photos keep their metadata, e.g. the GPS location**: files are
  stored byte for byte (owner, PRD-046 Q5 and Q6, 2026-12-09)); `AGENTS.md` (check A1b's
  paragraph against the shipped UI); `CHANGELOG.md`.
- PRD-046 § 10 metrics checked and written in the PRD; PRD status `shipped`; epic `done`.

## Acceptance

- [ ] New specs pass on CI (headless Chromium: the PDF case asserts the `attachment-card` fallback;
      the native viewers are A3's owner manual check).
- [ ] Docs and AGENTS.md updated; PRD-046 metrics filled.

## Guard tests

- The specs above are the guard: each security smoke fails if A1a's headers or type check are
  removed (checked once by hand by reverting the header in a scratch run).
