---
title: "fix(pages): HTML editor edges left open by #393 (CRLF paste, in-memory read, guide)"
status: backlog
priority: P2
updated: 2026-12-19
---

Epic: [[epic-html-pages]] · Card [[html-pages-edit]] ([#393](https://github.com/chatondearu/fluffmind/pull/393))
· ADR [[../decisions/ADR-033-html-pages-sandbox|ADR-033]] H7b. Size **S**. Notes of #393's "Not
verified" section that no card carries. Each item may be closed as "accepted, documented" by the
maintainer; ask before choosing.

## Goal

The known edges of the HTML page editor are fixed or explicitly accepted.

## Acceptance

- [ ] Pasting LF-only text into a CRLF page: today it lands as one line holding `\n` (CodeMirror
      splits on the file's separator). Fixed, or accepted and written in `apps/web/AGENTS.md`.
- [ ] `GET /api/pages/{*path}` reads the page into memory (≤ 25 MiB) to hash it; decide whether to
      stream it again (hash on write, not on read) or keep it, and write the decision in
      ADR-033.
- [ ] A JSON-escape-dense page hits `pages::BODY_LIMIT` below 25 MiB and is refused with nothing
      written: the editor's message says why (EN and FR), checked in a test.
- [ ] A user-guide line for editing a page exists (the guide page itself belongs to
      [[html-pages-share]]; if that page is not there yet, add it to `apps/docs/guide/` in this
      card and link it).
- [ ] The full `cargo test` and the parity suite run on `main` after the change (#393 did not
      re-run them after its rebase).
