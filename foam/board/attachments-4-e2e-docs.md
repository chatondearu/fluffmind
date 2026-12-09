---
title: "test(e2e): attachments end to end; docs and AGENTS.md"
status: in-review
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

PR: [#227](https://github.com/chatondearu/fluffmind/pull/227).

## Acceptance

- [ ] New specs pass on CI (headless Chromium: the PDF case asserts the `attachment-card` fallback;
      the native viewers are A3's owner manual check). Locally green (A3's two tests + A4's, three
      runs); CI pending on the PR.
- [x] Docs and AGENTS.md updated; PRD-046 metrics filled.

## Guard tests

- The specs above are the guard: each security smoke fails if A1a's headers or type check are
  removed (checked once by hand by reverting the header in a scratch run).
  Done 2026-12-09: with the non-PDF CSP set to `frame-ancestors 'self'` and both `sniff` checks
  of `attachments.rs` bypassed, A3's SVG test failed on its two dialogs (the script and `onload`
  ran) and A4's test on the HTML-named `.png` (200 instead of 415).

## Notes

- The A4 test is `e2e/parity/attachments.spec.ts` "paste, drop and Attach file …": the paste is a
  synthetic `ClipboardEvent` with a `File`, the drop a synthetic `DragEvent`, the button Playwright's
  file chooser. "The PDF frame renders" is asserted as the card (headless) here and as the frame
  with `pdfViewerEnabled` forced on in A3's second test.
- The oversized file is refused by the SPA's pre-check (no request); the binary's 413 is A1b's
  `the_size_cap_holds_with_and_without_a_content_length`. The fake PNG's toast comes from the
  binary's 415.
- Epic: PRD `shipped`, epic `in-review` (not `done`: A1a–A3 are still `in-review` on the board, they
  close on the owner's review, as for RS6).
